//! What lies about, as `detailed` draws it: cartons with print on them and rounds in their tray, a kit with its latches, armour with seams and buckles,
//! grenades with lever and ring, lenses, drones, crates. Each is as large as the plainer one of goods.rs, armour.rs and wares.rs, and has an outline and a
//! colour of its own, so that it is known from some way off. Words on them are of no language.

use sandbox_world::rng::hash2;

use super::super::armour::Kit;
use super::super::kit::{Find, Parts, GRIP, LONGER, MAGAZINE, MUZZLE, SIGHT, TWO};
use super::super::wares::{of as ware_of, Form, Sort};
use super::super::wear::{Item, EARS, EYES, NIGHT};
use super::super::world::LootKind;
use super::persons::{dark_poly, dark_rubber};
use super::rifles::{self, of, steel, Bench, Cycle, BARE, RUBBER};
use super::solid::{add, frame, lerp, mul, paint, Heap, Kind, Paint, V};
use super::{dark as patch, Dark, Model};

const UPRIGHT: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn heap(point: f32) -> Heap {
    Heap { all: Vec::with_capacity(90), least: point * 0.4, ..Heap::default() }
}

fn bench(all: &mut Heap, o: V, axes: [V; 3], point: f32) -> Bench<'_> {
    Bench { all, o, axes, point }
}

fn model(at: V, yaw: f32, all: Heap, dark: Vec<Dark>) -> Model {
    let mut m = Model::new(at, yaw, all.all);
    m.in_detail(Vec::new());
    m.dark = dark;
    m
}

fn lens(c: V, coat: V) -> Paint {
    Paint { c2: coat, ..paint(Kind::Lens, c) }
}

fn label(c: V, ink: V, seed: u32) -> Paint {
    Paint { c2: ink, seed, ..paint(Kind::Print, c) }
}

fn brass() -> Paint {
    of(Kind::Brass, [206.0, 158.0, 78.0], 2)
}

/// A round that stands on its case: brass, its neck, and the copper of the bullet.
fn round(all: &mut Heap, foot: V, up: V, big: f32) {
    let at = |t: f32| add(foot, mul(up, t * big));
    all.drum(at(0.0), at(0.036), 0.0062 * big, brass());
    all.drum(at(0.035), at(0.043), 0.0044 * big, brass());
    all.limb(at(0.042), at(0.054), 0.0037 * big, 0.0012 * big, of(Kind::Brass, [184.0, 108.0, 68.0], 2));
}

/// The crate that is left of somebody: boards with gaps between them, ledges nailed on, corners and hasps of iron, and stencilled words.
pub fn crate_of(at: V, yaw: f32, seed: u64, who: usize, point: f32) -> Model {
    let odd = hash2(seed ^ 0x6372_6174, who as i32, 1);
    let mut all = heap(point);
    let c = [[132.0, 106.0, 70.0], [96.0, 98.0, 66.0], [118.0, 94.0, 64.0]][(hash2(seed, 6, 6) % 3) as usize];
    let board = |k: u32| of(Kind::Timber, mul(c, 0.90 + 0.05 * (odd >> (k * 3 % 60) & 7) as f32 * 0.6), odd as u32 ^ k);
    let (ledge, iron) = (of(Kind::Timber, mul(c, 0.72), odd as u32 ^ 40), steel([78.0, 74.0, 68.0], 7));
    // What is between the boards is dark.
    all.cube([0.0, 0.17, 0.0], [0.332, 0.155, 0.192], UPRIGHT, of(Kind::Plain, [30.0, 25.0, 20.0], 1));
    let along = frame([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    for k in 0..3u32 {
        let y = 0.065 + 0.105 * k as f32;
        for s in [-1.0f32, 1.0] {
            all.cube([0.0, y, s * 0.190], [0.0100, 0.0490, 0.340], [along[0], along[1], along[2]], board(k + if s > 0.0 { 4 } else { 8 }));
            all.cube([s * 0.330, y, 0.0], [0.0100, 0.0490, 0.190], UPRIGHT, board(k + if s > 0.0 { 12 } else { 16 }));
        }
    }
    // The lid, of four boards, a little beside the rest.
    for k in 0..4u32 {
        all.cube([0.004, 0.348, -0.1635 + 0.109 * k as f32], [0.0520, 0.0140, 0.362], [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]], board(20 + k));
    }
    for x in [-0.245f32, 0.245] {
        all.cube([x, 0.18, 0.0], [0.033, 0.148, 0.2110], UPRIGHT, ledge);
        all.cube([x, 0.371, 0.0], [0.030, 0.0100, 0.2150], UPRIGHT, ledge);
    }
    all.fine = true;
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        for y in [0.050, 0.290] {
            all.cube([x * 0.318, y, z * 0.2010], [0.026, 0.034, 0.0022], UPRIGHT, iron);
            all.cube([x * 0.3412, y, z * 0.178], [0.0022, 0.034, 0.024], UPRIGHT, iron);
        }
    }
    if point < 0.010 {
        all.cube([0.0, 0.305, 0.2045], [0.020, 0.048, 0.0040], UPRIGHT, iron);
        all.drum([-0.026, 0.262, 0.212], [0.026, 0.262, 0.212], 0.0058, iron);
        // Rope to carry it by.
        for s in [-1.0f32, 1.0] {
            let rope = of(Kind::Nylon, [164.0, 144.0, 106.0], 5);
            for (a, b) in [((-0.055, 0.255), (-0.035, 0.205)), ((-0.035, 0.205), (0.035, 0.205)), ((0.035, 0.205), (0.055, 0.255))] {
                all.limb([s * 0.350, a.1, a.0], [s * 0.350, b.1, b.0], 0.0085, 0.0085, rope);
            }
        }
        for (x, y) in (0..3).flat_map(|k| [-0.245f32, 0.245].map(|x| (x, 0.065 + 0.105 * k as f32))) {
            for s in [-1.0f32, 1.0] {
                all.ball([x, y, s * 0.2110], [0.0055, 0.0055, 0.0020], UPRIGHT, iron);
            }
        }
    }
    all.cube([-0.01, 0.178, 0.2005], [0.150, 0.0270, 0.0006], UPRIGHT, label(mul(c, 1.02), [44.0, 40.0, 34.0], odd as u32 & 31));
    all.fine = false;
    model(at, yaw + (odd % 100) as f32 * 0.012 - 0.6, all, vec![patch([-0.18, 0.0], [0.18, 0.0], 0.29, 0.14, 0.5)])
}

/// What rounds are for, as their cartons show it: every one has an outline, a colour and a cartridge of its own, so that they are told apart before any sign says it.
struct Calibre {
    /// Half of the shut box: across, high and along; its card, and the band round it with its ink.
    half: V,
    card: V,
    band: V,
    ink: V,
    /// Of one round in metres: how thick the case is, how long it is, how long it is with the bullet, and how much of the bullet's width its tip has.
    round: [f32; 4],
    case: V,
    bullet: V,
    /// Rounds across and along in the tray.
    rows: (u32, u32),
}

/// By the number of the gun. The cartridges are as long and as thick as the real ones; the boxes are ours.
const CALIBRES: [Calibre; 4] = [
    // Tall and narrow, green, slender rounds.
    Calibre { half: [0.040, 0.070, 0.090], card: [92.0, 112.0, 76.0], band: [206.0, 214.0, 160.0], ink: [40.0, 46.0, 32.0], round: [0.0048, 0.0445, 0.057, 0.15], case: [206.0, 158.0, 78.0], bullet: [184.0, 108.0, 68.0], rows: (4, 7) },
    // A low square packet of brown paper, short rounds in dull steel.
    Calibre { half: [0.066, 0.040, 0.066], card: [164.0, 112.0, 68.0], band: [150.0, 46.0, 36.0], ink: [236.0, 222.0, 190.0], round: [0.0057, 0.0387, 0.056, 0.2], case: [112.0, 116.0, 96.0], bullet: [190.0, 120.0, 78.0], rows: (5, 5) },
    // Flat, long and blue, thick and blunt rounds.
    Calibre { half: [0.052, 0.022, 0.100], card: [58.0, 92.0, 138.0], band: [222.0, 226.0, 230.0], ink: [34.0, 48.0, 80.0], round: [0.0061, 0.0228, 0.0324, 0.55], case: [212.0, 168.0, 88.0], bullet: [196.0, 124.0, 80.0], rows: (5, 7) },
    // The largest, pale, with a black band, and the longest rounds.
    Calibre { half: [0.062, 0.078, 0.100], card: [202.0, 194.0, 166.0], band: [48.0, 46.0, 44.0], ink: [230.0, 224.0, 204.0], round: [0.0060, 0.0512, 0.071, 0.15], case: [206.0, 158.0, 78.0], bullet: [184.0, 108.0, 68.0], rows: (4, 5) },
];

/// One round standing on its case, `big` times as large as it is.
fn cartridge(all: &mut Heap, foot: V, up: V, c: &Calibre, big: f32) {
    let at = |t: f32| add(foot, mul(up, t * big));
    let [r, case, whole, tip] = c.round;
    // A rifle's case has a shoulder and a neck, that of the short gun goes straight up.
    let neck = if tip < 0.5 { 0.72 } else { 1.0 };
    let (metal, copper) = (of(Kind::Brass, c.case, 2), of(Kind::Brass, c.bullet, 2));
    all.drum(at(0.0), at(case * if neck < 1.0 { 0.82 } else { 1.0 }), r * big, metal);
    if neck < 1.0 {
        all.drum(at(case * 0.80), at(case), r * neck * big, metal);
    }
    all.limb(at(case * 0.97), at(whole), r * neck * 0.92 * big, r * neck * tip * big, copper);
}

/// The cartons of one calibre: one that is shut and a tray with the rounds standing in it.
fn cartons_of(all: &mut Heap, c: &Calibre, odd: u64, point: f32) {
    let [a, h, b] = c.half;
    let shell = of(Kind::Hide, c.card, 4);
    let shut = -0.016 - a;
    all.cube([shut, h, 0.0], c.half, UPRIGHT, shell);
    all.fine = true;
    all.cube([shut, h * 1.15, 0.0], [a + 0.0012, h * 0.42, b + 0.0012], UPRIGHT, label(c.band, c.ink, odd as u32 & 15));
    all.cube([shut, 2.0 * h + 0.0002, 0.0], [a * 0.82, 0.0006, b * 0.70], UPRIGHT, label(mul(c.card, 1.15), c.ink, odd as u32 & 15));
    all.fine = false;
    // The tray, as high as half a round stands.
    let turned = frame([0.35, 0.0, 1.0], [0.0, 1.0, 0.0]);
    let (wide, long) = (0.056, 0.080);
    let high = (c.round[1] * 0.55).max(0.012);
    let tray = [0.085, high, 0.020];
    all.cube(tray, [wide, high, long], turned, shell);
    all.fine = true;
    all.cube([0.085, 2.0 * high + 0.0005, 0.020], [wide - 0.004, 0.0008, long - 0.004], turned, of(Kind::Plain, [46.0, 40.0, 30.0], 1));
    // From farther off fewer and larger ones say the same.
    let (across, along, big) = if point < 0.0035 { (c.rows.0, c.rows.1, 1.28) } else { (2, 4, 1.9) };
    for (i, k) in (0..across).flat_map(|i| (0..along).map(move |k| (i, k))) {
        if (odd >> ((i * 7 + k) % 40) & 7) == 0 {
            continue;
        }
        let (x, z) = ((i as f32 + 0.5) / across as f32 - 0.5, (k as f32 + 0.5) / along as f32 - 0.5);
        cartridge(all, add([0.085, high * 1.1, 0.020], add(mul(turned[0], x * 0.100), mul(turned[2], z * 0.148))), [0.0, 1.0, 0.0], c, big);
    }
    for (x, z, a) in [(0.015f32, 0.128f32, 0.5f32), (0.052, 0.140, 2.0)] {
        cartridge(all, [x, c.round[0] * 1.3, z], [a.sin(), 0.0, a.cos()], c, 1.3);
    }
    all.fine = false;
}

/// A carton of rounds with print on all its sides, and its tray drawn out with the rounds standing in it.
fn cartons(all: &mut Heap, odd: u64, point: f32) {
    let kind = (odd % 3) as usize;
    let c = [[126.0, 122.0, 74.0], [168.0, 130.0, 78.0], [88.0, 104.0, 74.0]][kind];
    let ink = [[38.0, 36.0, 30.0], [94.0, 34.0, 28.0], [226.0, 220.0, 196.0]][kind];
    let shell = of(Kind::Hide, c, 4);
    let stripe = [[204.0, 170.0, 62.0], [206.0, 74.0, 48.0], [222.0, 204.0, 96.0]][kind];
    all.cube([-0.068, 0.060, 0.0], [0.058, 0.060, 0.088], UPRIGHT, shell);
    all.fine = true;
    all.cube([-0.068, 0.072, 0.0], [0.0592, 0.030, 0.0892], UPRIGHT, label(stripe, ink, odd as u32 & 15));
    all.cube([-0.068, 0.1202, 0.0], [0.048, 0.0006, 0.060], UPRIGHT, label(mul(c, 1.15), ink, odd as u32 & 15));
    // The flap at its end stands open.
    all.cube([-0.068, 0.111, 0.100], [0.056, 0.0010, 0.014], frame([0.0, 0.5, 1.0], [0.0, 1.0, -0.5]), Paint { c: mul(c, 0.8), ..shell });
    all.fine = false;
    let turned = frame([0.35, 0.0, 1.0], [0.0, 1.0, 0.0]);
    all.cube([0.085, 0.024, 0.020], [0.060, 0.024, 0.084], turned, shell);
    all.fine = true;
    all.cube([0.085, 0.0485, 0.020], [0.056, 0.0008, 0.080], turned, of(Kind::Plain, [46.0, 40.0, 30.0], 1));
    let many = point < 0.0035;
    let (across, along) = if many { (4, 6) } else { (2, 4) };
    let big = if many { 1.28 } else { 1.9 };
    for (i, k) in (0..across).flat_map(|i| (0..along).map(move |k| (i, k))) {
        if (odd >> ((i * 5 + k) % 40) & 7) == 0 {
            continue;
        }
        let (x, z) = ((i as f32 + 0.5) / across as f32 - 0.5, (k as f32 + 0.5) / along as f32 - 0.5);
        round(all, add([0.085, 0.040, 0.020], add(mul(turned[0], x * 0.108), mul(turned[2], z * 0.158))), [0.0, 1.0, 0.0], big);
    }
    // Two that fell out lie before it.
    for (x, z, a) in [(0.015f32, 0.128f32, 0.5f32), (0.052, 0.140, 2.0)] {
        round(all, [x, 0.0085, z], [a.sin(), 0.0, a.cos()], 1.3);
    }
    all.fine = false;
}

/// Lever, ring and the head they sit in, on top of a grenade: `y` where its body ends.
fn fuze(b: &mut Bench, y: f32, r: f32, odd: u64) {
    let (zinc, wire) = (steel([146.0, 144.0, 134.0], 5), steel([188.0, 182.0, 160.0], 5));
    b.drum([0.0, y - 0.004, 0.0], [0.0, y + 0.012, 0.0], 0.0165, zinc);
    b.drum([0.0, y + 0.012, 0.0], [0.0, y + 0.030, 0.0], 0.0125, zinc);
    b.cube([0.004, y + 0.032, 0.0], [0.0180, 0.0040, 0.0090], zinc);
    // The lever bends over the shoulder and lies along the side.
    b.cube_to([0.0265, y + 0.022, 0.0], [0.0080, 0.0120, 0.0016], [0.7, 0.7, 0.0], [-0.7, 0.7, 0.0], wire);
    b.cube_to([r + 0.0060, y - 0.030, 0.0], [0.0080, 0.0420, 0.0016], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], wire);
    // The ring on its pin.
    let (turn, n) = ((odd >> 20 & 63) as f32 * 0.02 - 0.6, 9);
    b.limb([-0.016, y + 0.022, 0.0], [0.014, y + 0.022, 0.0], 0.0018, 0.0018, wire);
    let at = |k: i32| { let a = k as f32 * std::f32::consts::TAU / n as f32; let (u, v) = (0.0145 * a.cos(), 0.0145 * a.sin()); [-0.0310 - u * 0.9, y + 0.0200 + v * 0.55 - u * 0.25, v * 0.83 + turn * 0.01] };
    for k in 0..n {
        b.limb(at(k), at(k + 1), 0.0019, 0.0019, wire);
    }
}

/// Something that lies there to be picked up, as [`super::goods::thing`]; `gun`: of a rifle which it is, and of rounds the gun they are for and one more, or 0
/// where a gun takes them all; `kit`: what is known of a helmet or a vest.
pub fn thing(kind: LootKind, gun: u8, kit: Option<Kit>, at: V, seed: u64, point: f32) -> Model {
    let odd = hash2(seed ^ 0x7468_696e, (at[0] * 50.0) as i32, (at[2] * 50.0) as i32);
    if matches!(kind, LootKind::Helmet | LootKind::Vest) {
        return armour(kind, kit.unwrap_or(Kit::new(kind, 2)), at, seed, point);
    }
    let mut all = heap(point);
    let part = |k: u32| (odd >> (k * 8) & 255) as f32 / 255.0;
    let mut lies: Vec<([f32; 2], [f32; 2], f32)> = Vec::new();
    let mut scope = None;
    match kind {
        LootKind::Rifle => {
            let side = [if odd & 1 == 0 { 1.0 } else { -1.0 }, 0.0, 0.0];
            rifles::rifle(&mut all, [0.0, 0.032, -0.12], [0.0, 0.0, 1.0], side, gun, Parts::default(), false, odd >> 8, point, Cycle::default(), false);
            lies.push(([0.0, -0.36], [0.0, 0.3], 0.03));
        }
        LootKind::Ammo => {
            match gun.checked_sub(1).and_then(|g| CALIBRES.get(g as usize)) {
                Some(c) => cartons_of(&mut all, c, odd, point),
                None => cartons(&mut all, odd, point),
            }
            lies.extend([([-0.065, -0.03], [-0.065, 0.03], 0.062), ([0.075, -0.01], [0.095, 0.05], 0.058)]);
        }
        LootKind::Grenade => {
            // Round, with a seam about its middle and a yellow ring of paint: what flies in pieces.
            let c = of(Kind::Hide, [72.0, 88.0, 52.0], 2);
            let b = &mut bench(&mut all, [0.0; 3], UPRIGHT, point);
            b.ball([0.0, 0.050, 0.0], [0.0460, 0.0500, 0.0460], c);
            b.all.fine = true;
            b.drum([0.0, 0.0485, 0.0], [0.0, 0.0515, 0.0], 0.0468, Paint { c: mul(c.c, 0.8), ..c });
            b.drum([0.0, 0.0700, 0.0], [0.0, 0.0760, 0.0], 0.0424, of(Kind::Plain, [222.0, 184.0, 52.0], 1));
            b.drum([0.0, 0.0, 0.0], [0.0, 0.004, 0.0], 0.0200, c);
            fuze(b, 0.097, 0.040, odd);
            lies.push(([0.0; 2], [0.0; 2], 0.035));
        }
        LootKind::Smoke | LootKind::Stun => {
            let b = &mut bench(&mut all, [0.0; 3], UPRIGHT, point);
            if kind == LootKind::Smoke {
                // A smooth can, pale, with a broad white band and holes in its lid.
                let c = of(Kind::Poly, [126.0, 138.0, 124.0], 2);
                b.drum([0.0, 0.0, 0.0], [0.0, 0.134, 0.0], 0.0335, c);
                b.all.fine = true;
                b.drum([0.0, 0.040, 0.0], [0.0, 0.094, 0.0], 0.0342, label([224.0, 222.0, 210.0], [44.0, 70.0, 58.0], odd as u32 & 7));
                for y in [0.0, 0.128] {
                    b.drum([0.0, y, 0.0], [0.0, y + 0.007, 0.0], 0.0352, Paint { c: mul(c.c, 0.86), ..c });
                }
                fuze(b, 0.136, 0.0335, odd);
            } else {
                // A cage of steel with rows of holes about a blue core: no other thing has holes.
                let (cage, core) = (steel([74.0, 76.0, 82.0], 2), of(Kind::Plain, [64.0, 104.0, 186.0], 2));
                b.drum([0.0, 0.006, 0.0], [0.0, 0.134, 0.0], 0.0318, cage);
                b.all.fine = true;
                for (row, k) in (0..4).flat_map(|r| (0..8).map(move |k| (r, k))) {
                    let a = (k as f32 + 0.5 * (row % 2) as f32) * std::f32::consts::TAU / 8.0;
                    let y = 0.030 + 0.027 * row as f32;
                    b.drum([0.029 * a.sin(), y, 0.029 * a.cos()], [0.0328 * a.sin(), y, 0.0328 * a.cos()], 0.0072, core);
                }
                for y in [0.0, 0.126] {
                    b.drum([0.0, y, 0.0], [0.0, y + 0.012, 0.0], 0.0385, cage);
                }
                fuze(b, 0.138, 0.0365, odd);
            }
            lies.push(([0.0; 2], [0.0; 2], 0.035));
        }
        LootKind::Medkit => {
            // A case of two shells that close on a seam, with latches, a handle that folds, feet, and the cross on every side.
            let (shell, red) = (of(Kind::Poly, [224.0, 222.0, 212.0], 6), of(Kind::Plain, [200.0, 36.0, 36.0], 1));
            let b = &mut bench(&mut all, [0.0, 0.0, 0.0], UPRIGHT, point);
            b.plate(0.0, &[(-0.110, 0.006), (-0.110, 0.094), (0.110, 0.094), (0.110, 0.006)], 0.160, 0.012, shell);
            b.plate(0.0, &[(-0.110, 0.098), (-0.110, 0.154), (0.110, 0.154), (0.110, 0.098)], 0.160, 0.012, Paint { c: mul(shell.c, 1.03), ..shell });
            b.cube([0.0, 0.096, 0.0], [0.1565, 0.006, 0.1065], of(Kind::Poly, [112.0, 112.0, 108.0], 2));
            b.all.fine = true;
            for (w, h) in [(0.050, 0.0165), (0.0165, 0.050)] {
                b.cube([0.0, 0.1543, 0.0], [w, 0.0010, h], red);
                b.cube([0.0, 0.052, 0.0], [w * 0.62, h * 0.62, 0.1110], red);
                b.cube([0.0, 0.052, 0.0], [0.1610, h * 0.62, w * 0.62], red);
            }
            b.cube([0.100, 0.1543, 0.072], [0.044, 0.0008, 0.020], label([212.0, 210.0, 200.0], [60.0, 62.0, 66.0], odd as u32 & 7));
            for x in [-0.095f32, 0.095] {
                b.cube([x, 0.098, 0.1120], [0.0140, 0.0210, 0.0040], steel([150.0, 150.0, 146.0], 3));
                b.cube([x, 0.103, 0.1165], [0.0100, 0.0100, 0.0016], steel([120.0, 120.0, 118.0], 3));
                b.cube([x, 0.098, -0.1115], [0.0200, 0.0080, 0.0030], steel([120.0, 120.0, 118.0], 3));
            }
            for (p, q) in [([-0.050, 0.108, 0.116], [-0.050, 0.108, 0.142]), ([-0.050, 0.108, 0.142], [0.050, 0.108, 0.142]), ([0.050, 0.108, 0.142], [0.050, 0.108, 0.116])] {
                b.limb(p, q, 0.0085, 0.0085, of(Kind::Poly, [64.0, 64.0, 66.0], 2));
            }
            for (x, z) in [(-0.13, -0.085), (0.13, -0.085), (-0.13, 0.085), (0.13, 0.085)] {
                b.drum([x, 0.0, z], [x, 0.008, z], 0.0100, of(Kind::Tread, RUBBER, 1));
            }
            lies.push(([-0.06, 0.0], [0.06, 0.0], 0.108));
        }
        _ => {
            // A scope on its mount, larger than it is.
            let axes = UPRIGHT;
            let o = [0.0, 0.0, 0.0];
            rifle_sight(&mut all, 5, o, axes, point);
            scope = Some(rests(&mut all));
        }
    }
    let dark = lies.into_iter().map(|(a, b, half)| Dark { from: a, to: b, wide: half + 0.025, soft: 0.05, deep: 0.55 }).chain(scope).collect();
    model(at, part(0) * std::f32::consts::TAU, all, dark)
}

/// Lays what is in the heap on the ground, where its lowest point touches it, and says where the ground is dark because of it: as long and as wide as it
/// is down there, and turned as it is.
fn rests(all: &mut Heap) -> Dark {
    let tips: Vec<V> = all.all.iter().flat_map(|s| s.tips()).collect();
    let low = tips.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    if !low.is_finite() {
        return patch([0.0; 2], [0.0; 2], 0.03, 0.03, 0.5);
    }
    // A millimetre into the earth, or a line of light would be seen under it.
    all.all.iter_mut().for_each(|s| s.shift([0.0, -low - 0.001, 0.0]));
    // What hangs high over the ground darkens it little.
    let near: Vec<[f32; 2]> = tips.iter().filter(|p| p[1] - low < 0.045).map(|p| [p[0], p[2]]).collect();
    let n = near.len() as f32;
    let mid = near.iter().fold([0.0; 2], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
    let (a, b, c) = near.iter().fold((0.0, 0.0, 0.0), |s, p| { let (x, z) = (p[0] - mid[0], p[1] - mid[1]); (s.0 + x * x, s.1 + x * z, s.2 + z * z) });
    let way = 0.5 * (2.0 * b).atan2(a - c);
    let way = [way.cos(), way.sin()];
    let range = |of: &dyn Fn([f32; 2]) -> f32| near.iter().map(|p| of([p[0] - mid[0], p[1] - mid[1]])).fold((f32::INFINITY, f32::NEG_INFINITY), |r, v| (r.0.min(v), r.1.max(v)));
    let (along, aside) = (range(&|p| p[0] * way[0] + p[1] * way[1]), range(&|p| p[1] * way[0] - p[0] * way[1]));
    let half = ((aside.1 - aside.0) / 2.0).max(0.004);
    let at = |t: f32| { let s = (aside.0 + aside.1) / 2.0; [mid[0] + way[0] * t - way[1] * s, mid[1] + way[1] * t + way[0] * s] };
    let (from, to) = (along.0 + half, along.1 - half);
    let (from, to) = if from < to { (from, to) } else { ((along.0 + along.1) / 2.0, (along.0 + along.1) / 2.0) };
    // It reaches a little beyond it and is gone within two fingers.
    patch(at(from), at(to), half + 0.016, 0.030, 0.55)
}

/// A sight that makes larger, by itself on the ground: twice as large as on a gun, standing on its clamps.
fn rifle_sight(all: &mut Heap, kind: u8, o: V, axes: [V; 3], point: f32) {
    let mut own = Heap { least: all.least / 1.7, ..Heap::default() };
    rifles::loose_part(&mut own, [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 0, Parts::default().with(SIGHT, kind), point / 1.7);
    for mut s in own.all {
        s.shift(add(mul(axes[1], -0.0385), [0.0, 0.0, -0.035]));
        s.scale(1.7);
        s.shift(o);
        all.all.push(s);
    }
}

/// A helmet or a vest that lies there.
fn armour(kind: LootKind, kit: Kit, at: V, seed: u64, point: f32) -> Model {
    let mut m = super::armour::thing(kind, kit, at, seed, point);
    let odd = hash2(seed ^ 0x7468_696e, (at[0] * 50.0) as i32, (at[2] * 50.0) as i32);
    let mut all = Heap { least: point * 0.4, fine: true, ..Heap::default() };
    if kind == LootKind::Helmet {
        for s in &mut m.all {
            s.paint = match s.paint.kind {
                Kind::Camo => Paint { kind: Kind::Drab, c3: lerp(mul(s.paint.c, 1.22), [150.0, 140.0, 108.0], 0.35), c2: lerp(mul(s.paint.c2, 0.92), [104.0, 84.0, 58.0], 0.3), ..s.paint },
                Kind::Metal => Paint { c2: lerp(s.paint.c, BARE, 0.6), ..of(if kit.level == 1 { Kind::Poly } else { Kind::Steel }, s.paint.c, 5) },
                Kind::Canvas => Paint { kind: Kind::Nylon, ..s.paint },
                Kind::Rubber => Paint { kind: Kind::Poly, ..s.paint },
                _ => s.paint,
            };
        }
        // Pads inside, and the strap that hangs out of it over the ground.
        let strap = of(Kind::Nylon, [70.0, 66.0, 56.0], 3);
        for s in [-1.0f32, 1.0] {
            all.flat_limb([s * 0.090, 0.022, 0.060], [s * 0.060, 0.007, 0.170], 0.0090, 0.0090, [1.0, 0.0, 0.0], 0.3, strap);
            all.flat_limb([s * 0.060, 0.007, 0.170], [s * 0.012, 0.007, 0.205], 0.0090, 0.0090, [1.0, 0.0, 0.0], 0.3, strap);
        }
        all.cube([0.0, 0.0085, 0.208], [0.0160, 0.0050, 0.0110], UPRIGHT, dark_poly());
        if kit.level == 2 {
            all.cube([0.0, 0.136, 0.1265], [0.0140, 0.0150, 0.0035], UPRIGHT, steel([62.0, 62.0, 62.0], 2));
            for s in [-1.0f32, 1.0] {
                for k in 0..4 {
                    all.cube([s * 0.1220, 0.095, -0.052 + 0.028 * k as f32], [0.0010, 0.0052, 0.0080], UPRIGHT, of(Kind::Poly, [20.0; 3], 1));
                }
            }
        }
    } else {
        let base = m.all.iter().find(|s| s.paint.kind == Kind::Canvas).map_or([90.0; 3], |s| s.paint.c);
        for s in &mut m.all {
            if s.paint.kind == Kind::Canvas {
                s.paint.kind = if s.paint.c == base && s.is_boxy() { Kind::Molle } else { Kind::Nylon };
            }
        }
        let high = m.all.iter().flat_map(|s| s.ends).map(|(p, r)| p[1] + r * 0.6).fold(0.0, f32::max).min(0.20);
        let strap = of(Kind::Nylon, mul(base, 0.72), 4);
        // Straps with buckles lie beside it, and a label with its size in the collar.
        for s in [-1.0f32, 1.0] {
            all.flat_limb([s * 0.155, 0.030, -0.090], [s * 0.235, 0.007, -0.060], 0.0145, 0.0145, [0.0, 0.0, 1.0], 0.25, strap);
            all.cube([s * 0.245, 0.0080, -0.057], [0.0150, 0.0055, 0.0190], UPRIGHT, dark_poly());
        }
        all.cube([0.0, high * 0.74, 0.085], [0.040, 0.0016, 0.016], UPRIGHT, label(mul(base, 1.5).map(|v| v.min(210.0)), [34.0; 3], odd as u32 & 7));
    }
    all.fine = false;
    let (yaw, dark) = (m.yaw, std::mem::take(&mut m.dark));
    let mut whole = Heap { all: std::mem::take(&mut m.all), ..Heap::default() };
    whole.all.extend(all.all);
    model(at, yaw, whole, dark)
}

/// A drone about its own middle: a body of two shells, a camera in its fork, arms that fold, motors, two blades on each, lamps and a battery.
pub(in super::super) fn quad(all: &mut Heap, camera: u8, turns: f32, point: f32) {
    let (shell, dark) = (of(Kind::Poly, [96.0, 100.0, 104.0], 3), of(Kind::Poly, [50.0, 52.0, 55.0], 3));
    let eye = [[60.0, 74.0, 110.0], [120.0, 60.0, 60.0], [60.0, 130.0, 70.0], [170.0, 190.0, 200.0], [90.0, 170.0, 190.0], [220.0, 120.0, 60.0], [240.0, 170.0, 70.0]][camera as usize % 7];
    let b = &mut bench(all, [0.0; 3], UPRIGHT, point);
    b.plate(0.0, &[(-0.105, 0.072), (-0.098, 0.052), (0.082, 0.052), (0.112, 0.070), (0.104, 0.082), (-0.105, 0.084)], 0.0410, 0.010, dark);
    b.plate(0.0, &[(-0.100, 0.080), (-0.088, 0.103), (0.040, 0.106), (0.098, 0.084)], 0.0360, 0.010, shell);
    b.all.fine = true;
    b.cube([0.0, 0.0965, -0.102], [0.0260, 0.0100, 0.0060], dark);
    for k in 0..4 {
        b.cube([-0.0135 + 0.009 * k as f32, 0.0965, -0.1085], [0.0026, 0.0018, 0.0008], of(Kind::Lamp, if k < 3 { [90.0, 220.0, 120.0] } else { [60.0, 76.0, 64.0] }, 1));
    }
    b.cube([0.0, 0.1052, -0.010], [0.0200, 0.0006, 0.0220], label([206.0, 206.0, 198.0], [48.0, 50.0, 54.0], u32::from(camera)));
    // The camera, hung in a fork under its nose.
    for s in [-1.0f32, 1.0] {
        b.cube([s * 0.0290, 0.0400, 0.0850], [0.0028, 0.0150, 0.0080], shell);
    }
    b.all.fine = false;
    b.ball([0.0, 0.0340, 0.0860], [0.0240, 0.0220, 0.0240], dark);
    b.all.fine = true;
    b.drum([0.0, 0.0340, 0.0960], [0.0, 0.0340, 0.1120], 0.0160, dark);
    b.drum([0.0, 0.0340, 0.1115], [0.0, 0.0340, 0.1128], 0.0130, lens(mul(eye, 0.35), eye));
    b.all.fine = false;
    for (n, (x, z)) in [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)].into_iter().enumerate() {
        let end = [x * 0.130, 0.088, z * 0.130];
        b.limb([x * 0.030, 0.078, z * 0.060], end, 0.0115, 0.0085, shell);
        b.drum([end[0], 0.080, end[2]], [end[0], 0.108, end[2]], 0.0150, dark);
        b.all.fine = true;
        b.limb([end[0], 0.082, end[2]], [end[0] * 1.03, 0.020, end[2] * 1.03], 0.0058, 0.0046, dark);
        b.drum([end[0], 0.108, end[2]], [end[0], 0.114, end[2]], 0.0070, steel([150.0, 150.0, 150.0], 1));
        b.ball([end[0], 0.0790, end[2]], [0.0050, 0.0040, 0.0050], of(Kind::Lamp, if z > 0.0 { [70.0, 220.0, 110.0] } else { [230.0, 60.0, 50.0] }, 1));
        if turns > 0.5 {
            b.drum([end[0], 0.1115, end[2]], [end[0], 0.1135, end[2]], 0.0650, of(Kind::Lens, [84.0, 88.0, 92.0], 1));
        } else {
            let a = n as f32 * 0.9 + 0.4;
            for s in [0.0f32, std::f32::consts::PI] {
                let way = [(a + s).sin(), 0.0, (a + s).cos()];
                b.cube_to(add([end[0], 0.1135, end[2]], mul(way, 0.034)), [0.0062, 0.0009, 0.0330], way, [0.25 * way[2], 1.0, -0.25 * way[0]], dark);
            }
        }
        b.all.fine = false;
    }
}

pub fn drone(at: V, camera: u8, way: f32, turns: bool, point: f32) -> Model {
    let mut all = heap(point);
    quad(&mut all, camera, if turns { 1.0 } else { 0.0 }, point);
    model(at, way, all, Vec::new())
}

/// A wire from one end to the other on two pegs, and the grenade that is tied to the first.
pub fn trip([a, b]: [V; 2], point: f32) -> Model {
    let mut all = heap(point);
    let to = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    // As the plainer one has it: no thicker, and it is no easier to see.
    all.limb([0.0; 3], to, 0.0025, 0.0025, paint(Kind::Metal, [176.0, 178.0, 180.0]));
    let wood = of(Kind::Timber, [104.0, 82.0, 54.0], 3);
    for end in [[0.0; 3], to] {
        all.limb([end[0], end[1] - 0.24, end[2]], [end[0], end[1] + 0.03, end[2]], 0.012, 0.010, wood);
        all.fine = true;
        all.drum([end[0], end[1] - 0.006, end[2]], [end[0], end[1] + 0.006, end[2]], 0.0140, steel([150.0, 150.0, 148.0], 2));
        all.fine = false;
    }
    let body = of(Kind::Hide, [62.0, 76.0, 46.0], 2);
    all.ball([0.030, -0.030, 0.030], [0.034, 0.046, 0.034], UPRIGHT, body);
    all.fine = true;
    all.drum([0.030, 0.010, 0.030], [0.030, 0.030, 0.030], 0.0120, steel([146.0, 144.0, 134.0], 5));
    all.cube([0.062, -0.018, 0.034], [0.0016, 0.034, 0.0070], UPRIGHT, steel([180.0, 176.0, 156.0], 5));
    for y in [-0.014f32, -0.040] {
        all.drum([0.020, y - 0.004, 0.022], [0.020, y + 0.004, 0.022], 0.0400, of(Kind::Nylon, [52.0, 52.0, 50.0], 2));
    }
    all.fine = false;
    model(a, 0.0, all, Vec::new())
}

/// Glasses, sights for the night and what goes on the ears, twice as large as they are.
fn worn(all: &mut Heap, item: Item, point: f32) {
    use super::super::earwear::{HEADSET, WIRELESS};
    let dark = of(Kind::Poly, [44.0, 45.0, 48.0], 3);
    let b = &mut bench(all, [0.0; 3], UPRIGHT, point);
    match item.place as usize {
        EYES => {
            // On their rims, the arms half folded.
            for s in [-1.0f32, 1.0] {
                b.ball([s * 0.066, 0.046, 0.0], [0.0560, 0.0440, 0.0120], lens([30.0, 27.0, 26.0], [150.0, 100.0, 50.0]));
                for k in 0..10 {
                    let p = |k: i32| { let a = k as f32 * 0.628; [s * 0.066 + 0.0570 * a.cos(), 0.046 + 0.0450 * a.sin(), 0.002 - 0.01 * (a.cos() * s).max(0.0)] };
                    b.limb(p(k), p(k + 1), 0.0055, 0.0055, dark);
                }
                b.limb([s * 0.124, 0.062, -0.006], [s * 0.132, 0.050, -0.130], 0.0065, 0.0060, dark);
                b.limb([s * 0.132, 0.050, -0.130], [s * 0.120, 0.012, -0.205], 0.0060, 0.0085, dark);
            }
            b.limb([-0.014, 0.062, 0.004], [0.014, 0.062, 0.004], 0.0060, 0.0060, dark);
        }
        NIGHT => {
            let at: &[f32] = match item.kind { 3 => &[-0.06, 0.06], 4 => &[-0.15, -0.05, 0.05, 0.15], _ => &[0.0] };
            let r = if item.kind == 4 { 0.040 } else { 0.048 };
            let glow = if item.kind == 5 { ([40.0, 24.0, 18.0], [230.0, 110.0, 50.0]) } else { ([18.0, 34.0, 24.0], [70.0, 200.0, 110.0]) };
            let c = of(Kind::Poly, if item.kind == 5 { [112.0, 98.0, 74.0] } else { [52.0, 56.0, 50.0] }, 3);
            for x in at {
                b.drum([*x, 0.055, -0.060], [*x, 0.055, 0.060], r * 0.86, c);
                b.drum([*x, 0.055, 0.045], [*x, 0.055, 0.100], r, c);
                b.drum([*x, 0.055, -0.100], [*x, 0.055, -0.055], r * 0.92, dark_rubber());
                b.all.fine = true;
                for z in [0.056, 0.068, 0.080] {
                    b.drum([*x, 0.055, z], [*x, 0.055, z + 0.005], r * 1.04, dark);
                }
                b.drum([*x, 0.055, 0.0995], [*x, 0.055, 0.1020], r * 0.80, lens(glow.0, glow.1));
                b.drum([*x, 0.055, -0.1020], [*x, 0.055, -0.0995], r * 0.60, lens(glow.0, glow.1));
                b.all.fine = false;
            }
            // The bridge, the arm that goes on the helmet, its battery and a knob.
            b.cube([0.0, 0.104, -0.010], [0.022 + at.len() as f32 * 0.022, 0.0110, 0.0260], c);
            b.cube([0.0, 0.124, -0.045], [0.0170, 0.0140, 0.0480], dark);
            b.all.fine = true;
            b.drum([0.030, 0.118, 0.010], [0.048, 0.118, 0.010], 0.0100, dark);
            b.cube([0.0, 0.1385, -0.060], [0.0120, 0.0008, 0.0160], label([196.0, 186.0, 120.0], [30.0; 3], 3));
        }
        EARS if item.kind == HEADSET => {
            let arc = |k: i32| { let a = k as f32 * 0.35; [0.140 * a.sin(), 0.042, 0.140 * a.cos()] };
            (-4..4).for_each(|k| b.limb(arc(k), arc(k + 1), 0.0130, 0.0130, dark_rubber()));
            for s in [-1.0f32, 1.0] {
                let cup = of(Kind::Poly, [92.0, 98.0, 74.0], 4);
                b.drum([s * 0.088, 0.052, -0.040], [s * 0.110, 0.052, -0.040], 0.0500, dark_rubber());
                b.drum([s * 0.108, 0.052, -0.040], [s * 0.150, 0.052, -0.040], 0.0470, cup);
                b.ball([s * 0.148, 0.052, -0.040], [0.0160, 0.0400, 0.0400], cup);
                b.all.fine = true;
                b.limb([s * 0.136, 0.050, -0.010], [s * 0.134, 0.044, 0.045], 0.0050, 0.0050, steel([130.0, 130.0, 128.0], 2));
                b.all.fine = false;
            }
            // What he speaks into, on its bent arm.
            b.limb([-0.140, 0.030, -0.070], [-0.120, 0.016, -0.160], 0.0042, 0.0042, dark);
            b.limb([-0.120, 0.016, -0.160], [-0.050, 0.016, -0.190], 0.0042, 0.0042, dark);
            b.ball([-0.044, 0.018, -0.192], [0.0150, 0.0110, 0.0110], dark_rubber());
        }
        EARS => {
            let free = item.kind == WIRELESS;
            let c = of(Kind::Poly, if free { [214.0, 214.0, 212.0] } else { [56.0, 56.0, 60.0] }, 3);
            for s in [-1.0f32, 1.0] {
                b.ball([s * 0.060, 0.030, 0.050], [0.0260, 0.0220, 0.0260], c);
                b.ball([s * 0.060, 0.032, 0.076], [0.0150, 0.0150, 0.0140], dark_rubber());
                b.limb([s * 0.060, 0.020, 0.050], [s * 0.052, 0.012, if free { -0.018 } else { -0.060 }], 0.0085, if free { 0.0070 } else { 0.0032 }, c);
                if !free {
                    b.limb([s * 0.052, 0.012, -0.060], [s * 0.010, 0.006, -0.130], 0.0032, 0.0032, c);
                }
            }
            if free {
                b.plate(0.0, &[(-0.125, 0.0), (-0.125, 0.028), (-0.055, 0.028), (-0.055, 0.0)], 0.060, 0.010, c);
                b.cube([0.0, 0.030, -0.090], [0.058, 0.0022, 0.033], Paint { c: mul(c.c, 0.8), ..c });
            } else {
                b.limb([0.010, 0.006, -0.130], [0.030, 0.006, -0.200], 0.0036, 0.0036, c);
                b.cube([0.0, 0.0080, -0.130], [0.0110, 0.0070, 0.0160], dark);
            }
        }
        _ => {}
    }
    all.fine = false;
}

/// Guns, parts, what is worn, drones and wire where they lie, as [`super::goods::find`].
pub fn find(what: &Find, at: V, seed: u64, point: f32) -> Model {
    let odd = hash2(seed ^ 0x6669_6e64, (at[0] * 50.0) as i32, (at[2] * 50.0) as i32);
    let mut all = heap(point);
    let side = [if odd & 1 == 0 { 1.0 } else { -1.0 }, 0.0, 0.0];
    let yaw = (odd >> 8 & 255) as f32 * 0.0246;
    let dark = match what {
        Find::Gun(p) => {
            let grip = [0.0, 0.032, -0.12];
            rifles::rifle(&mut all, grip, [0.0, 0.0, 1.0], side, p.gun, p.parts, p.parts.times() > 1.0, odd >> 8, point, Cycle::default(), false);
            rifles::fit(&mut all, grip, [0.0, 0.0, 1.0], side, p.gun, p.parts, false, point);
            let dark = rests(&mut all);
            // Most of a gun is no wider than its body, whatever stands out of that.
            Dark { wide: dark.wide.min(0.075), ..dark }
        }
        Find::Part { slot, kind } => {
            const LARGE: f32 = 2.0;
            let s = *slot as usize;
            if s == SIGHT && *kind >= TWO {
                rifle_sight(&mut all, *kind, [0.0; 3], UPRIGHT, point);
                rests(&mut all)
            } else if s == MAGAZINE {
                // On its side, with the first rounds looking out.
                let gun = (odd >> 30 & 1) as u8;
                rifles::loose_magazine(&mut all, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], gun, odd, *kind == LONGER, point / 1.8);
                for k in &mut all.all {
                    k.scale(1.8);
                    k.shift([0.0, 0.026, 0.13]);
                }
                rests(&mut all)
            } else {
                let place: V = match s { SIGHT => [0.0, 0.07, 0.04], MUZZLE => [0.0, 0.006, 0.56], GRIP => [0.0, -0.07, 0.305], _ => [0.034, 0.004, 0.33] };
                let turned = frame([0.0, 0.0, 1.0], side);
                let o = add(add(mul(turned[0], -place[0]), mul(turned[1], -place[1])), mul(turned[2], -place[2]));
                rifles::loose_part(&mut all, o, [0.0, 0.0, 1.0], side, 0, Parts::default().with(s, *kind), point / LARGE);
                all.all.iter_mut().for_each(|k| k.scale(LARGE));
                rests(&mut all)
            }
        }
        Find::Wear(item) => {
            worn(&mut all, *item, point);
            patch([0.0, -0.1], [0.0, 0.1], 0.13, 0.08, 0.5)
        }
        Find::Drone { camera, .. } => {
            quad(&mut all, *camera, 0.0, point);
            patch([0.0, -0.12], [0.0, 0.12], 0.17, 0.08, 0.5)
        }
        Find::Wire => {
            // A spool on its side: the turns of the wire, two flanges with holes, and a loose end.
            let wire = steel([158.0, 160.0, 164.0], 2);
            let flange = of(Kind::Poly, [62.0, 78.0, 54.0], 3);
            all.drum([-0.032, 0.052, 0.0], [0.032, 0.052, 0.0], 0.0300, wire);
            all.fine = true;
            for k in 0..8 {
                all.drum([-0.030 + 0.0082 * k as f32, 0.052, 0.0], [-0.0265 + 0.0082 * k as f32, 0.052, 0.0], 0.0330, Paint { c: mul(wire.c, if k % 2 == 0 { 1.0 } else { 0.86 }), ..wire });
            }
            all.fine = false;
            for s in [-1.0f32, 1.0] {
                all.drum([s * 0.033, 0.052, 0.0], [s * 0.040, 0.052, 0.0], 0.0520, flange);
                all.fine = true;
                all.drum([s * 0.040, 0.052, 0.0], [s * 0.0406, 0.052, 0.0], 0.0130, of(Kind::Plain, [18.0; 3], 1));
                for k in 0..5 {
                    let a = k as f32 * 1.257;
                    all.drum([s * 0.040, 0.052 + 0.032 * a.cos(), 0.032 * a.sin()], [s * 0.0405, 0.052 + 0.032 * a.cos(), 0.032 * a.sin()], 0.0080, of(Kind::Plain, [30.0, 36.0, 28.0], 1));
                }
                all.fine = false;
            }
            for (a, b) in [([0.0, 0.020, 0.030], [0.030, 0.006, 0.090]), ([0.030, 0.006, 0.090], [0.070, 0.004, 0.130]), ([0.070, 0.004, 0.130], [0.060, 0.004, 0.180])] {
                all.limb(a, b, 0.0034, 0.0034, wire);
            }
            patch([0.0, -0.05], [0.0, 0.05], 0.06, 0.06, 0.5)
        }
    };
    model(at, yaw, all, vec![dark])
}

/// What lies about in a raid, as [`super::wares::ware`]: the sizes and the colours are those of its table.
pub fn ware(n: u8, at: V, seed: u64, point: f32) -> Model {
    let w = ware_of(n);
    let odd = hash2(seed ^ 0x7761_7265, (at[0] * 50.0) as i32, (at[2] * 50.0) as i32);
    let mut all = heap(point);
    let (a, b) = (0.09 * f32::from(w.cells[0]) + 0.02, 0.09 * f32::from(w.cells[1]) + 0.02);
    let print = u32::from(n) * 7 + 3;
    let light = w.paint[1] > 120.0;
    let ink: V = if light { [40.0, 38.0, 36.0] } else { [228.0, 222.0, 200.0] };
    let mut r = b * 0.9;
    match (w.sort, w.form) {
        (Sort::Thrown(kind), _) => return thing(kind, 0, None, at, seed, point),
        (Sort::Armour { vest, level }, _) => { let kind = if vest { LootKind::Vest } else { LootKind::Helmet }; return armour(kind, Kit::new(kind, level), at, seed, point) }
        (Sort::Rounds(_), _) | (_, Form::Box) => {
            // A carton with a flap that is glued over, and print round it.
            let c = of(Kind::Hide, w.paint, odd as u32);
            // Those for another gun than the first have the outline and the rounds of their calibre.
            if let Sort::Rounds(code @ 3..) = w.sort {
                let own = &CALIBRES[code as usize / 3 % 4];
                let [a, h, b] = own.half;
                all.cube([0.0, h, 0.0], own.half, UPRIGHT, c);
                all.fine = true;
                all.cube([0.0, h * 1.1, 0.0], [a + 0.0010, h * 0.45, b + 0.0010], UPRIGHT, label(lerp(w.paint, [236.0, 228.0, 200.0], 0.72), [44.0, 40.0, 36.0], print));
                all.cube([0.0, 2.0 * h + 0.0008, 0.0], [a * 0.98, 0.0010, 0.016], UPRIGHT, of(Kind::Hide, [186.0, 160.0, 112.0], 2));
                for k in 0..3 {
                    cartridge(&mut all, [a + 0.022 + 0.004 * k as f32, 0.0, b * 0.5 - 0.034 * k as f32], [0.0, 1.0, 0.0], own, 1.7);
                }
                return model(at, (odd % 628) as f32 * 0.01, all, vec![patch([-a * 0.6, 0.0], [a * 0.6, 0.0], b * 0.9, 0.09, 0.5)]);
            }
            all.cube([0.0, 0.070, 0.0], [a, 0.070, b], UPRIGHT, c);
            all.fine = true;
            all.cube([0.0, 0.074, 0.0], [a + 0.0010, 0.034, b + 0.0010], UPRIGHT, label(lerp(w.paint, [236.0, 228.0, 200.0], 0.72), [44.0, 40.0, 36.0], print));
            all.cube([0.0, 0.1408, 0.0], [a * 0.98, 0.0010, 0.020], UPRIGHT, of(Kind::Hide, [186.0, 160.0, 112.0], 2));
            if matches!(w.sort, Sort::Rounds(_)) {
                // What is in it is drawn on it, and three stand beside it.
                for k in 0..3 {
                    round(&mut all, [a + 0.022 + 0.004 * k as f32, 0.0, b * 0.5 - 0.034 * k as f32], [0.0, 1.0, 0.0], 1.7);
                }
            }
            all.fine = false;
        }
        (_, Form::Case) => {
            let shell = of(Kind::Poly, w.paint, odd as u32);
            let dark = of(Kind::Poly, mul(w.paint, 0.45), 2);
            let b2 = &mut bench(&mut all, [0.0; 3], UPRIGHT, point);
            b2.plate(0.0, &[(-b, 0.004), (-b, 0.094), (b, 0.094), (b, 0.004)], a, 0.012, shell);
            b2.plate(0.0, &[(-b, 0.100), (-b, 0.150), (b, 0.150), (b, 0.100)], a, 0.012, shell);
            b2.cube([0.0, 0.097, 0.0], [a - 0.004, 0.005, b - 0.004], dark);
            b2.all.fine = true;
            for x in [-0.6f32, 0.6] {
                // Ribs over the lid and two latches.
                b2.cube([x * a * 1.1, 0.0765, 0.0], [0.0100, 0.0760, b + 0.0030], Paint { c: mul(w.paint, 0.88), ..shell });
                b2.cube([x * a * 0.72, 0.100, b + 0.0030], [0.0130, 0.0190, 0.0040], steel([150.0, 150.0, 146.0], 3));
            }
            for (p, q) in [([-0.045, 0.108, b], [-0.045, 0.108, b + 0.024]), ([-0.045, 0.108, b + 0.024], [0.045, 0.108, b + 0.024]), ([0.045, 0.108, b + 0.024], [0.045, 0.108, b])] {
                b2.limb(p, q, 0.0078, 0.0078, dark);
            }
            if matches!(w.sort, Sort::Medical { .. } | Sort::Cure(_)) {
                let red = of(Kind::Plain, [204.0, 38.0, 36.0], 1);
                for (x, z) in [(0.050, 0.0160), (0.0160, 0.050)] {
                    b2.cube([0.0, 0.1508, 0.0], [x, 0.0012, z], red);
                    b2.cube([0.0, 0.048, 0.0], [x * 0.55, z * 0.55, b + 0.0012], red);
                }
            } else {
                b2.cube([0.0, 0.1506, 0.0], [a * 0.44, 0.0010, b * 0.42], label(lerp(w.paint, [232.0, 228.0, 210.0], 0.7), [40.0, 40.0, 42.0], print));
            }
        }
        (_, Form::Roll) => {
            if matches!(w.sort, Sort::Medical { .. } | Sort::Cure(_)) {
                // Dressings: rolls of gauze in paper, with a red mark.
                let c = of(Kind::Drab, w.paint, 3);
                for (x, z, r) in [(-0.040f32, 0.0f32, 0.040f32), (0.045, 0.010, 0.036)] {
                    all.drum([x, r, z - 0.055], [x, r, z + 0.055], r, c);
                    all.fine = true;
                    all.drum([x, r, z - 0.0556], [x, r, z + 0.0556], r * 0.32, Paint { c: mul(w.paint, 0.5), ..c });
                    all.drum([x, r, z - 0.020], [x, r, z + 0.020], r + 0.0010, label([232.0, 228.0, 218.0], [196.0, 44.0, 40.0], print));
                    all.fine = false;
                }
            } else {
                // A coil: the turns lie side by side about an open middle.
                let wire = Paint { c2: lerp(w.paint, [240.0; 3], 0.4), ..steel(w.paint, 2) };
                let wire = if w.paint[0] > w.paint[2] * 1.5 { of(Kind::Brass, w.paint, 2) } else { wire };
                let n = 14;
                for (row, k) in (0..4).flat_map(|row| (0..n).map(move |k| (row, k))) {
                    let p = |k: i32| { let t = k as f32 * std::f32::consts::TAU / n as f32; [b * 0.82 * t.sin() * 1.1, 0.014 + 0.020 * row as f32, b * 0.82 * t.cos()] };
                    all.limb(p(k), p(k + 1), 0.0125, 0.0125, wire);
                }
                all.fine = true;
                for s in [-1.0f32, 1.0] {
                    all.cube([0.0, 0.045, s * b * 0.82], [0.008, 0.050, 0.020], UPRIGHT, of(Kind::Nylon, [60.0, 60.0, 62.0], 2));
                }
                all.fine = false;
            }
        }
        (_, Form::Tin) => {
            let c = Paint { c2: BARE, ..steel(w.paint, odd as u32) };
            r = b * 0.8;
            all.drum([0.0, 0.0, 0.0], [0.0, 0.150, 0.0], r, c);
            all.fine = true;
            for y in [0.0, 0.144] {
                all.drum([0.0, y, 0.0], [0.0, y + 0.006, 0.0], r + 0.0022, steel([168.0, 168.0, 164.0], 2));
            }
            all.drum([0.0, 0.030, 0.0], [0.0, 0.116, 0.0], r + 0.0010, label(lerp(w.paint, [238.0, 230.0, 206.0], if light { 0.35 } else { 0.75 }), if light { [40.0, 38.0, 40.0] } else { mul(w.paint, 0.5) }, print));
            all.drum([0.0, 0.096, 0.0], [0.0, 0.106, 0.0], r + 0.0014, of(Kind::Plain, w.paint, 1));
            all.drum([0.0, 0.1500, 0.0], [0.0, 0.1506, 0.0], r * 0.78, steel([140.0, 140.0, 136.0], 2));
            all.fine = false;
        }
        (_, Form::Board) => {
            let c = of(Kind::Poly, w.paint, odd as u32);
            all.cube([0.0, 0.010, 0.0], [a, 0.008, b * 1.2], UPRIGHT, c);
            all.fine = true;
            if w.paint[1] > w.paint[0] * 1.4 {
                // A plate of a machine: chips with legs, tracks, and a row of gold along its edge.
                for (k, (x, z, p, q)) in [(0.03f32, 0.02f32, 0.030f32, 0.030f32), (-0.05, 0.05, 0.018, 0.028), (-0.05, -0.04, 0.024, 0.014), (0.05, -0.06, 0.016, 0.016)].into_iter().enumerate() {
                    all.cube([x, 0.0215, z], [p, 0.0045, q], UPRIGHT, label([38.0, 38.0, 42.0], [150.0, 150.0, 150.0], k as u32));
                    all.cube([x, 0.0190, z], [p + 0.005, 0.0012, q * 0.9], UPRIGHT, steel([170.0, 170.0, 168.0], 2));
                }
                all.cube([0.0, 0.0186, -b * 1.12], [a * 0.8, 0.0010, 0.0080], UPRIGHT, brass());
                for x in [-0.07f32, 0.075] {
                    all.drum([x, 0.018, 0.085], [x, 0.046, 0.085], 0.0110, of(Kind::Plain, [44.0, 62.0, 110.0], 1));
                }
            } else {
                // A book or a board: pages between two covers, and a label.
                all.cube([0.004, 0.024, 0.0], [a - 0.004, 0.008, b * 1.2 - 0.006], UPRIGHT, of(Kind::Hide, [214.0, 206.0, 184.0], 4));
                all.cube([0.0, 0.036, 0.0], [a, 0.005, b * 1.2], UPRIGHT, c);
                all.cube([0.0, 0.0412, b * 0.35], [a * 0.6, 0.0008, b * 0.34], UPRIGHT, label([222.0, 214.0, 188.0], ink, print));
            }
            all.fine = false;
        }
        (_, Form::Key) => {
            // On a tag of its colour, larger than life or nobody would find it.
            let metal = steel([196.0, 192.0, 178.0], 2);
            all.cube([0.0, 0.010, 0.0], [0.070, 0.010, 0.045], UPRIGHT, of(Kind::Poly, w.paint, 3));
            all.fine = true;
            all.cube([0.010, 0.0204, 0.0], [0.044, 0.0008, 0.028], UPRIGHT, label([232.0, 228.0, 212.0], [40.0; 3], print));
            for k in 0..8 {
                let p = |k: i32, r: f32, x: f32| { let t = k as f32 * 0.785; [x + r * t.cos(), 0.010, r * t.sin()] };
                all.limb(p(k, 0.020, -0.082), p(k + 1, 0.020, -0.082), 0.0032, 0.0032, metal);
                all.limb(p(k, 0.024, 0.110), p(k + 1, 0.024, 0.110), 0.0070, 0.0070, metal);
            }
            all.cube([0.185, 0.010, 0.0], [0.056, 0.0050, 0.0070], UPRIGHT, metal);
            for (x, z) in [(0.198f32, 0.014f32), (0.212, 0.018), (0.226, 0.013)] {
                all.cube([x, 0.010, z * 0.7], [0.0045, 0.0045, z * 0.6], UPRIGHT, metal);
            }
            all.fine = false;
        }
        (_, Form::Heap) => {
            // Castings: a body with ribs, a shaft with a flange, a box of cables and bolts.
            let (c, dark) = (Paint { c2: BARE, ..steel(w.paint, odd as u32) }, steel(mul(w.paint, 0.55), 2));
            let y = 0.100;
            all.drum([-a * 0.72, y, 0.0], [a * 0.46, y, 0.0], b * 0.68, c);
            for k in 0..6 {
                let x = -a * 0.62 + a * 0.19 * k as f32;
                all.drum([x, y, 0.0], [x + 0.007, y, 0.0], b * 0.78, c);
            }
            all.drum([a * 0.44, y, 0.0], [a * 0.54, y, 0.0], b * 0.84, dark);
            all.drum([a * 0.50, y, 0.0], [a * 0.98, y, 0.0], 0.0150, steel([176.0, 176.0, 172.0], 2));
            all.cube([-a * 0.10, 0.012, 0.0], [a * 0.60, 0.012, b * 0.62], UPRIGHT, dark);
            all.fine = true;
            all.cube([-a * 0.12, y + b * 0.68 + 0.018, 0.0], [0.045, 0.024, 0.034], UPRIGHT, dark);
            all.cube([-a * 0.12, y, b * 0.69], [0.040, 0.024, 0.0200], UPRIGHT, label([210.0, 206.0, 188.0], [44.0; 3], print));
            for k in 0..6 {
                let t = k as f32 * 1.047;
                all.drum([a * 0.54, y + b * 0.64 * t.cos(), b * 0.64 * t.sin()], [a * 0.57, y + b * 0.64 * t.cos(), b * 0.64 * t.sin()], 0.0075, steel([150.0, 150.0, 146.0], 2));
            }
            all.limb([-a * 0.12 + 0.045, y + b * 0.68 + 0.02, 0.0], [a * 0.3, y + b * 0.5, b * 0.9], 0.0062, 0.0062, of(Kind::Poly, [176.0, 52.0, 44.0], 1));
            all.limb([a * 0.3, y + b * 0.5, b * 0.9], [a * 0.5, 0.006, b * 1.1], 0.0062, 0.0062, of(Kind::Poly, [176.0, 52.0, 44.0], 1));
            all.fine = false;
        }
    }
    model(at, (odd % 628) as f32 * 0.01, all, vec![patch([-a * 0.6, 0.0], [a * 0.6, 0.0], r.max(b * 0.9), 0.09, 0.5)])
}

#[cfg(test)]
mod tests {
    use super::super::super::wares::WARES;
    use super::*;

    /// How much of the ground about its foot a thing covers as it is seen from above, and how high it is.
    fn covers(m: &Model) -> (f32, f32) {
        let hits: Vec<f32> = (0..3600).filter_map(|i| m.first(m.world([(i % 60) as f32 * 0.02 - 0.59, 3.0, (i / 60) as f32 * 0.02 - 0.59]), [0.0, -1.0, 0.0])).collect();
        (hits.len() as f32 * 0.0004, 3.0 - hits.iter().copied().fold(3.0, f32::min))
    }

    #[test]
    fn a_thing_is_as_large_as_the_plainer_one_and_stands_on_the_ground() {
        let at = [12.0, 0.0, 7.0];
        for kind in LootKind::ALL.into_iter().chain([LootKind::Scope]) {
            let (one, two) = (covers(&thing(kind, 0, None, at, 3, 0.0)), covers(&if matches!(kind, LootKind::Helmet | LootKind::Vest) { super::super::armour::thing(kind, Kit::new(kind, 2), at, 3, 0.0) } else { super::super::goods::thing(kind, 0, at, 3, 0.0) }));
            assert!((0.55..1.8).contains(&(one.0 / two.0)) && (one.1 - two.1).abs() < 0.06, "{kind:?}: covers {} and is {} high, the plainer one {} and {}", one.0, one.1, two.0, two.1);
        }
        for n in 0..WARES.len() as u8 {
            let (one, two) = (covers(&ware(n, at, 3, 0.0)), covers(&super::super::wares::ware(n, at, 3, 0.0)));
            assert!(one.0 > 0.004 && one.0 < two.0 * 2.2 + 0.03 && one.1 < 0.5 && one.1 > 0.01, "{}: {one:?} and {two:?}", WARES[n as usize].name);
        }
    }

    #[test]
    fn cartons_of_every_calibre_have_an_outline_and_a_colour_of_their_own() {
        let at = [12.0, 0.0, 7.0];
        let look = |gun: u8, point: f32| {
            let m = thing(LootKind::Ammo, gun, None, at, 3, point);
            let largest = m.all.iter().max_by(|a, b| a.thick().total_cmp(&b.thick())).unwrap().paint.c;
            (covers(&m), largest)
        };
        // Close by, and as from fifteen metres.
        for point in [0.0, 0.02] {
            let all: Vec<_> = (1..=4).map(|g| look(g, point)).collect();
            for (i, j) in (0..4).flat_map(|i| (i + 1..4).map(move |j| (i, j))) {
                let off: f32 = (0..3).map(|k| (all[i].1[k] - all[j].1[k]).powi(2)).sum::<f32>().sqrt();
                assert!(off > 40.0, "{i} and {j} at {point}: {:?} {:?}", all[i].1, all[j].1);
                let (p, q) = (all[i].0, all[j].0);
                assert!((p.0 / q.0 - 1.0).abs() > 0.05 || (p.1 - q.1).abs() > 0.008, "{i} and {j} at {point}: {p:?} {q:?}");
            }
            assert!(all.iter().all(|a| (0.02..0.10).contains(&a.0.0) && (0.05..0.20).contains(&a.0.1)), "{all:?}");
        }
    }

    #[test]
    fn grenades_are_told_apart_by_their_colours_and_outlines() {
        let bands: Vec<V> = [LootKind::Grenade, LootKind::Smoke, LootKind::Stun].map(|k| {
            let m = thing(k, 0, None, [3.0, 0.0, 3.0], 3, 0.0);
            let largest = m.all.iter().max_by(|a, b| a.thick().total_cmp(&b.thick())).unwrap();
            largest.paint.c
        }).to_vec();
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let off: f32 = (0..3).map(|k| (bands[i][k] - bands[j][k]).powi(2)).sum::<f32>().sqrt();
            assert!(off > 30.0, "{:?} and {:?}", bands[i], bands[j]);
        }
    }
}
