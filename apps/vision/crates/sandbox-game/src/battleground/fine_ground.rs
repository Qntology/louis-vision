//! What lies about on the ground with `detailed`: stones with their shadows, pebbles, dead leaves, twigs, paper, bottles, tins and planks. Every one is a
//! shape of a few words, asked for where a look meets the ground: nothing is kept, nothing stands up, and nobody's foot or round knows of it. Which of them
//! lie at a place goes by what the ground is made of there. So far off that one of them is smaller than a point it is gone, softly, before it can sparkle.

use sandbox_world::rng::hash2;

use super::outdoors::below;
use super::plants::part_of;

type C = [f32; 3];

/// Sides of the squares with one thing each at most, and how large at most that is: near by there are more small ones than large ones.
const NETS: [(f32, f32); 3] = [(0.61, 0.20), (0.27, 0.085), (0.10, 0.03)];

/// What a place is made of, 0 to 1 each, for what lies there.
#[derive(Clone, Copy, Default)]
pub(super) struct Made {
    /// Of stones: the edge of a road, a slope of rock, gravel.
    pub stony: f32,
    /// Under trees.
    pub leafy: f32,
    /// Where people live and pass.
    pub lived: f32,
    /// Nothing but earth.
    pub bare: f32,
}

/// Something at a place, or its shadow.
#[derive(Clone, Copy)]
pub(super) struct Lies {
    pub c: C,
    pub cover: f32,
    /// How it leans there, to the east and to the north.
    pub lean: [f32; 2],
    /// How much of the sun is kept from what lies beside it.
    pub shade: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Stone,
    Leaf,
    Twig,
    Paper,
    Bottle,
    Tin,
    Plank,
}

fn mix(a: C, b: C, t: f32) -> C {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// What lies at a place. `wide`: metres of ground in a point of the picture. `slant`: how far a shadow falls for every metre of height, to east and north.
pub(super) fn lies(seed: u64, made: &Made, x: f32, z: f32, wide: f32, slant: [f32; 2]) -> Option<Lies> {
    let mut all = Lies { c: [0.0; 3], cover: 0.0, lean: [0.0; 2], shade: 0.0 };
    for (n, (side, most)) in NETS.into_iter().enumerate() {
        let there = part_of(wide, most * 1.3);
        if there <= 0.0 || all.cover > 0.9 {
            continue;
        }
        let (i, j) = (below(x / side), below(z / side));
        let dice = hash2(seed ^ 0x6c69_6573 ^ n as u64, i as i32, j as i32);
        let of = |shift: u32| (dice >> shift & 255) as f32 / 255.0;
        // More of all where much of it lies about: in heaps, not evenly.
        let Some(kind) = pick(made, n, of(0), of(8)) else { continue };
        let size = most * (0.35 + 0.65 * of(16) * of(24)) * match kind { Kind::Leaf => 0.62, Kind::Paper => 0.75, Kind::Bottle => 0.55, Kind::Tin => 0.34, _ => 1.0 };
        // All of it and of its shadow stays in its square.
        let room = (side - 2.0 * most).max(0.0);
        let (cx, cz) = (i * side + most + room * of(32), j * side + most + room * of(40));
        let turn = of(48) * std::f32::consts::TAU;
        let (s, c) = turn.sin_cos();
        let local = |x: f32, z: f32| { let (dx, dz) = (x - cx, z - cz); ((dx * c + dz * s) / size, (dz * c - dx * s) / size) };
        let soft = (wide / size).max(0.04);
        let (half, high) = match kind {
            Kind::Stone => ([1.0, 0.62 + 0.3 * of(56)], 0.34),
            Kind::Leaf => ([1.0, 0.42], 0.14),
            Kind::Twig => ([1.0, 0.045], 0.10),
            Kind::Paper => ([0.72, 1.0], 0.05),
            Kind::Bottle => ([1.0, 0.30], 0.3),
            Kind::Tin => ([0.85, 0.52], 0.6),
            Kind::Plank => ([1.0, 0.17], 0.12),
        };
        // 1 on it, 0 beside it, and how far from its middle.
        let on = |(u, v): (f32, f32)| -> f32 {
            let (a, b) = (u / half[0], v / half[1]);
            let off = match kind {
                Kind::Stone => a.hypot(b) * (1.0 + 0.10 * (b.atan2(a) * 3.0 + turn * 5.0).sin() + 0.05 * (b.atan2(a) * 7.0).sin()),
                Kind::Leaf => { let bent = b - 0.35 * a * a * (of(56) - 0.5); (bent.abs() / (1.0 - a * a).max(0.02)).max(a.abs()) }
                Kind::Twig => (a.abs()).max((b + 4.0 * (a * 2.3 + turn).sin() * (1.0 - 0.4 * a.abs())).abs()),
                Kind::Bottle => a.abs().max(b.abs() / if a > 0.35 { 0.4 } else { 1.0 }),
                Kind::Paper | Kind::Tin | Kind::Plank => a.abs().max(b.abs()),
            };
            ((1.0 - off) * half[1] / soft + 0.5).clamp(0.0, 1.0)
        };
        let here = local(x, z);
        if here.0.abs().max(here.1.abs()) > 2.2 {
            continue;
        }
        let cover = on(here) * there * (1.0 - all.cover);
        // Its shadow: what stands between this place and the sun, seen at half its height.
        let dark = [0.5f32, 1.0].iter().map(|h| on(local(x + slant[0] * size * high * h, z + slant[1] * size * high * h))).fold(0.0, f32::max);
        // And where it touches the ground hardly any sky comes in.
        let close = (1.0 - ((here.0 / half[0]).hypot(here.1 / half[1]) - 1.0) / 0.35).clamp(0.0, 1.0) * if high > 0.3 { 0.35 } else { 0.15 };
        all.shade = all.shade.max((dark.max(close)) * there * (1.0 - cover));
        if cover <= 0.01 {
            continue;
        }
        let (u, v) = (here.0 / half[0], here.1 / half[1]);
        let (paint, tone) = (of(56), 0.75 + 0.5 * of(32));
        let (colour, rises): (C, [f32; 2]) = match kind {
            Kind::Stone => {
                let grey = mix([128.0, 118.0, 104.0], [176.0, 166.0, 150.0], of(40));
                let speck = 0.5 + 0.5 * (u * 3.1 + 2.3 * (v * 2.7 + turn).sin() + turn * 9.0).sin() * (v * 4.3 - u * 1.9 + paint * 7.0).cos();
                (mix(grey, [150.0, 104.0, 74.0], 0.5 * step(0.7, 1.0, paint)).map(|c| c * (0.88 + 0.2 * speck) * tone), [-u * 0.7, -v * 0.8])
            }
            Kind::Leaf => {
                let old = [[132.0, 92.0, 52.0], [168.0, 126.0, 66.0], [104.0, 72.0, 46.0], [176.0, 98.0, 46.0], [140.0, 138.0, 62.0]][(paint * 4.99) as usize];
                (old.map(|c| c * tone * if v.abs() < 0.1 { 1.14 } else { 1.0 - 0.10 * v }), [0.1 * u, -0.45 * v])
            }
            Kind::Twig => ([118.0, 98.0, 76.0].map(|c| c * tone), [0.0, -0.8 * v.clamp(-1.0, 1.0)]),
            Kind::Paper => {
                // Crumpled, with lines of print that no one can read.
                let print = f32::from(below(v * 9.0) as i32 & 1 == 0 && u.abs() < 0.8 && paint > 0.4) * 0.16 * part_of(wide, size * 0.25);
                ([206.0, 200.0, 184.0].map(|c| c * (1.0 - print) * (0.84 + 0.2 * paint)), [0.3 * (u * 6.0 + turn).sin(), 0.3 * (v * 5.0).sin()])
            }
            Kind::Bottle => {
                let label = u.abs() < 0.28 + 0.1 && u < 0.1;
                (if label { [190.0, 178.0, 150.0] } else { [[62.0, 88.0, 58.0], [104.0, 70.0, 38.0], [150.0, 164.0, 160.0]][(paint * 2.99) as usize] }.map(|c| c * (0.8 + 0.5 * step(0.5, 0.1, (v + 0.35).abs()))), [0.0, -1.1 * v])
            }
            Kind::Tin => ([[164.0, 160.0, 152.0], [150.0, 62.0, 48.0], [60.0, 96.0, 120.0]][(paint * 2.99) as usize].map(|c| c * (0.9 + 0.2 * f32::from(u.abs() > 0.86))), [0.0, -1.2 * v]),
            Kind::Plank => ([146.0, 126.0, 100.0].map(|c| c * tone * (1.0 - 0.14 * (v * 9.0 + (u * 3.0).sin()).sin().abs())), [0.0, 0.0]),
        };
        let leans = [rises[0] * c - rises[1] * s, rises[0] * s + rises[1] * c];
        let share = cover / (all.cover + cover);
        all.c = mix(all.c, colour, share);
        all.lean = [0, 1].map(|k| all.lean[k] + (leans[k] - all.lean[k]) * share);
        all.cover += cover;
    }
    (all.cover > 0.01 || all.shade > 0.01).then_some(all)
}

fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What lies in a square of net `n`, if anything does. Two dice: whether, and what.
fn pick(made: &Made, n: usize, whether: f32, what: f32) -> Option<Kind> {
    let much = [
        0.16 * made.stony + 0.06 * made.leafy + 0.045 * made.lived + 0.02 * made.bare,
        0.55 * made.stony + 0.40 * made.leafy + 0.07 * made.lived + 0.08 * made.bare,
        0.75 * made.stony + 0.45 * made.leafy + 0.16 * made.lived + 0.24 * made.bare,
    ][n];
    if whether >= much {
        return None;
    }
    let all = (made.stony + made.leafy + made.lived * 0.6 + made.bare).max(1e-3);
    let what = what * all;
    Some(if what < made.leafy {
        // The first of it twigs.
        if (what / made.leafy.max(1e-3)) < [0.75, 0.3, 0.16][n] { Kind::Twig } else { Kind::Leaf }
    } else if what < made.leafy + made.lived * 0.6 && n < 2 {
        let t = (what - made.leafy) / (made.lived * 0.6).max(1e-3);
        if n == 0 { if t < 0.3 { Kind::Plank } else if t < 0.6 { Kind::Bottle } else if t < 0.8 { Kind::Paper } else { Kind::Stone } } else if t < 0.18 { Kind::Tin } else if t < 0.34 { Kind::Paper } else if t < 0.72 { Kind::Stone } else { Kind::Twig }
    } else {
        Kind::Stone
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_lies_where_there_is_more_of_it_and_nothing_of_it_is_seen_from_far() {
        let covered = |made: Made, wide: f32| (0..40_000).filter_map(|k| lies(3, &made, (k % 200) as f32 * 0.037, (k / 200) as f32 * 0.041, wide, [0.4, 0.3])).map(|l| l.cover).sum::<f32>() / 40_000.0;
        let (stony, bare) = (Made { stony: 1.0, ..Made::default() }, Made { bare: 1.0, ..Made::default() });
        assert!(covered(stony, 0.002) > 0.05 && covered(bare, 0.002) > 0.002 && covered(stony, 0.002) > 3.0 * covered(bare, 0.002), "{} {}", covered(stony, 0.002), covered(bare, 0.002));
        assert_eq!(covered(Made::default(), 0.002), 0.0);
        assert!(covered(stony, 0.01) < covered(stony, 0.002) && covered(stony, 0.5) == 0.0);
    }

    #[test]
    fn nothing_is_cut_off_at_the_edge_of_its_square() {
        let made = Made { stony: 0.5, leafy: 0.5, lived: 1.0, bare: 0.5 };
        for (n, (side, _)) in NETS.into_iter().enumerate() {
            for k in 0..20_000 {
                let (x, z) = (((k / 100) as f32 + 1e-4) * side, k as f32 * 0.0137);
                let there = lies(9, &made, x, z, 0.001, [0.0, 0.0]).map_or(0.0, |l| l.cover);
                // At a border of the widest net nothing of that net may lie; of the others something may.
                assert!(n > 0 || there < 1.0 || lies(9, &made, x - 2e-4, z, 0.001, [0.0, 0.0]).map_or(0.0, |l| l.cover) > 0.5, "{x} {z}");
            }
        }
    }
}
