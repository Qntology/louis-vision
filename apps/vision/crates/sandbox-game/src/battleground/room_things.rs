//! The things of offices, workshops, stores, kitchens and baths, and what hangs on walls and lies on floors. A thing with a body has boxes among the blocks,
//! which hide and stop what boxes do, and with `detailed` two more layers of look: relief that is painted on the sides of its boxes (gaps of drawers, handles,
//! vents, labels, rubbed edges, rust at the foot), and what is round or aslant as true solids (props.rs), drawn only near by.

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, V};
use super::furniture::{Part, Stuff};
use super::houses::cloud;
use super::props::{metal, of, plain, printed, Build};

type C = [f32; 3];

/// A side of a box with relief of its own. What is not the front of it is plain painted steel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Face {
    /// Four drawers of a filing cabinet.
    Filing,
    /// Two steel doors with vents and a swivel handle.
    Doors,
    /// Three lockers side by side.
    Lockers,
    /// Six drawers of a tool cabinet, each of its own height.
    Tools,
    /// Three drawers of a desk.
    Desk,
    /// A drawer over a door, every 0.6 m.
    Kitchen,
    /// Wooden doors high on a kitchen wall.
    Cupboards,
    /// The tiles behind a kitchen.
    Tiles,
    /// A worktop with a sink let into it, and one with four rings.
    Sink,
    Stove,
    /// A water dispenser: its taps, its tray and its door.
    Dispenser,
    /// An upright of a steel rack, with its rows of holes.
    Post,
    /// Painted steel, rubbed at its edges and rusty at its foot.
    Enamel,
    /// A board with holes on which tools hang.
    Pegboard,
    /// The thick top of a workbench, cut and oiled.
    Bench,
    Keys,
    /// Rows of binders on shelves behind an open door.
    Binders,
    /// A canister with its ribs.
    Canister,
    /// The rim of a bathtub or a basin, and what is inside of it.
    Bowl,
    /// Boards of a pallet, with gaps between them.
    Pallet,
}

const STEELS: [C; 4] = [[138.0, 142.0, 140.0], [94.0, 116.0, 102.0], [172.0, 164.0, 142.0], [92.0, 108.0, 128.0]];
const DARK: C = [48.0, 50.0, 52.0];
const CHROME: C = [188.0, 188.0, 182.0];
const BARE: C = [152.0, 148.0, 140.0];
const RUST: C = [118.0, 70.0, 42.0];
const WHITE: C = [204.0, 202.0, 194.0];
const PAPER: C = [214.0, 208.0, 190.0];
const CARD: C = [158.0, 126.0, 88.0];
const TIMBER: C = [150.0, 112.0, 72.0];

fn times(c: C, k: f32) -> C {
    c.map(|v| v * k)
}

fn mix(a: C, b: C, k: f32) -> C {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k.clamp(0.0, 1.0))
}

/// How much of a point of the picture `p` wide is taken by a line of half width `wide` that lies `off` from its middle.
fn line(off: f32, wide: f32, p: f32) -> f32 {
    (1.0 - (off.abs() - wide).max(0.0) / p.max(0.0015)).clamp(0.0, 1.0) * (wide * 2.0 / (wide * 2.0).max(p)).min(1.0)
}

/// The same of a plate with half sides `w` and `h`.
fn plate(x: f32, y: f32, [w, h]: [f32; 2], [px, py]: [f32; 2]) -> f32 {
    line(x, w, px) * line(y, h, py)
}

/// A gap between two leaves: dark, with the lit lip of what is under it.
fn gap(c: C, off: f32, p: f32) -> C {
    let c = mix(c, times(c, 0.22), line(off, 0.004, p));
    mix(c, times(c, 1.30), line(off + 0.010, 0.003, p))
}

/// A handle that stands out: bright, and its shadow under it.
fn handle(c: C, x: f32, y: f32, half: [f32; 2], p: [f32; 2]) -> C {
    let c = mix(c, times(c, 0.45), plate(x, y + half[1] * 2.2, [half[0], half[1] * 1.3], p));
    let shine = mix(times(CHROME, 0.75), CHROME, ((y / half[1].max(1e-4)) * 0.5 + 0.5).clamp(0.0, 1.0));
    mix(c, shine, plate(x, y, half, p))
}

/// Paint on steel: uneven, rubbed to the metal at edges, rust creeping up from the floor and dust lying on it.
fn enamel(c: C, [s, long]: [f32; 2], [v, high]: [f32; 2], [ps, pv]: [f32; 2], odd: f32) -> C {
    let fine = ps.max(pv);
    let mut c = times(c, 0.92 + 0.14 * cloud(s / 0.35 + odd, v / 0.45, fine / 0.35));
    let rim = s.min(long - s).min(v).min(high - v).max(0.0);
    // Most of a side is far from its edges: the chips are asked for only near them.
    if rim < 0.02 {
        let spots = cloud(s / 0.045 - odd, v / 0.045, fine / 0.045);
        c = mix(c, BARE, (1.0 - rim / 0.018).clamp(0.0, 1.0) * ((spots - 0.52) * 5.0).clamp(0.0, 1.0));
        c = times(c, 1.0 + 0.14 * line(rim - 0.004, 0.002, fine));
    }
    // Only what begins at the floor can rust from there.
    if high > 0.25 && v < 0.22 {
        let low = (1.0 - v / (0.06 + 0.16 * cloud(s / 0.11 + odd, 0.3, ps / 0.11))).clamp(0.0, 1.0);
        c = mix(c, RUST, low * ((cloud(s / 0.03, v / 0.03 + odd, fine / 0.03) - 0.35) * 2.5).clamp(0.0, 1.0));
    }
    c
}

/// Wood with its grain along the longer side.
fn timber(c: C, [s, long]: [f32; 2], [v, high]: [f32; 2], [ps, pv]: [f32; 2], odd: f32) -> C {
    let (a, b, pa, pb) = if long >= high { (s, v, ps, pv) } else { (v, s, pv, ps) };
    let grain = cloud(a / 0.4 + odd, b / 0.014, (pa / 0.4).max(pb / 0.014));
    let broad = cloud(a / 1.2 - odd, b / 0.09, (pa / 1.2).max(pb / 0.09));
    times(c, (0.84 + 0.22 * grain) * (0.88 + 0.24 * broad))
}

/// The colour of one of these sides at a place of it. `s`, `v`: along it and up it, or across a top, with the size of the side.
pub(super) fn paint(face: Face, base: C, front: bool, top: bool, along @ [s, long]: [f32; 2], up @ [v, high]: [f32; 2], p @ [ps, pv]: [f32; 2], number: u32) -> C {
    let odd = number as f32 * 0.37;
    let fine = ps.max(pv);
    let die = |k: f32| ((k * 12.9898 + odd * 7.13).sin() * 43758.547).fract().abs();
    let steel = || enamel(base, along, up, p, odd);
    match face {
        Face::Enamel => steel(),
        Face::Post => {
            let c = steel();
            let hole = ((v / 0.05).fract() - 0.5) * 0.05;
            mix(c, times(c, 0.25), plate(s - long / 2.0, hole, [0.006, 0.012], p))
        }
        Face::Filing if front => {
            let deep = high / 4.0;
            let (k, w) = ((v / deep).floor(), v.rem_euclid(deep));
            let x = s - long / 2.0;
            let mut c = times(steel(), 0.97 + 0.06 * die(k));
            c = gap(gap(c, w, pv), w - deep, pv);
            c = gap(gap(c, s - 0.014, ps), s - long + 0.014, ps);
            // Rubbed bare about the handle, where fingers go.
            let near = (1.0 - (x / 0.11).hypot((w - deep * 0.52) / 0.055)).clamp(0.0, 1.0);
            c = mix(c, BARE, near * ((cloud(s / 0.02, v / 0.02, fine / 0.02) - 0.3) * 1.5).clamp(0.0, 0.75));
            c = handle(c, x, w - deep * 0.55, [0.075, 0.011], p);
            let label = w - deep * 0.79;
            c = mix(c, CHROME, plate(x, label, [0.058, 0.028], p));
            c = mix(c, PAPER, plate(x, label, [0.050, 0.020], p));
            c = mix(c, DARK, plate(x + 0.008 * die(k + 3.0), label, [0.012 + 0.022 * die(k), 0.003], p));
            let lock = (s - long + 0.045).hypot(v - high + 0.045);
            mix(mix(c, CHROME, line(lock, 0.013, fine)), DARK, line(lock, 0.005, fine))
        }
        Face::Doors if front => {
            let half = long / 2.0;
            let door = if s < half { half / 2.0 } else { half * 1.5 };
            let x = s - door;
            let mut c = times(steel(), if s < half { 1.0 } else { 0.95 });
            c = gap(gap(gap(c, s - half, ps), s - 0.016, ps), s - long + 0.016, ps);
            c = gap(gap(c, v - 0.016, pv), v - high + 0.016, pv);
            for (from, to) in [(0.10, 0.27), (high - 0.28, high - 0.11)] {
                if v > from && v < to {
                    let slit = ((v - from) / 0.034).fract() * 0.034 - 0.012;
                    c = mix(c, times(c, 0.18), plate(x, slit, [0.11, 0.006], p));
                    c = mix(c, times(c, 1.35), plate(x, slit + 0.011, [0.11, 0.003], p));
                }
            }
            for at in [0.22, high * 0.5, high - 0.24] {
                c = mix(c, times(BARE, 0.8), plate(s.min(long - s) - 0.012, v - at, [0.008, 0.045], p));
            }
            let (x, y) = (s - half - 0.055, v - high * 0.53);
            c = mix(c, times(CHROME, 0.8), plate(x, y, [0.026, 0.06], p));
            c = handle(c, x, y - 0.01, [0.011, 0.05], p);
            mix(c, DARK, line(x.hypot(y + 0.085), 0.008, fine))
        }
        Face::Lockers if front => {
            let wide = long / 3.0;
            let (k, u) = ((s / wide).floor(), s.rem_euclid(wide));
            let x = u - wide / 2.0;
            let mut c = times(steel(), 0.90 + 0.18 * die(k));
            c = gap(gap(c, u - 0.006, ps), u - wide + 0.006, ps);
            c = gap(gap(c, v - 0.035, pv), v - high + 0.035, pv);
            for from in [0.13, high - 0.28] {
                if v > from && v < from + 0.12 {
                    let slit = ((v - from) / 0.03).fract() * 0.03 - 0.012;
                    c = mix(c, times(c, 0.16), plate(x, slit, [0.075, 0.005], p));
                    c = mix(c, times(c, 1.4), plate(x, slit + 0.009, [0.075, 0.003], p));
                }
            }
            // The number on its plate, in bars that are no letters.
            let y = v - (high - 0.40);
            c = mix(c, PAPER, plate(x, y, [0.045, 0.028], p));
            for n in 0..3 {
                let tall = 0.008 + 0.01 * die(k * 3.0 + n as f32);
                c = mix(c, DARK, plate(x - 0.022 + 0.022 * n as f32, y, [0.005, tall], p));
            }
            c = handle(c, u - wide + 0.06, v - high * 0.52, [0.012, 0.045], p);
            c = mix(c, DARK, line((u - wide + 0.06).hypot(v - high * 0.52 + 0.085), 0.008, fine));
            // Somebody kicked one of them.
            let dent = (x / 0.11).hypot((v - high * (0.25 + 0.2 * die(9.0))) / 0.09);
            if k == (die(5.0) * 3.0).floor() { times(c, 1.0 - 0.22 * (1.0 - dent).clamp(0.0, 1.0) + 0.3 * line(dent - 0.9, 0.08, fine / 0.1)) } else { c }
        }
        Face::Tools if front => {
            let down = high - v;
            let mut from = 0.0;
            let mut c = steel();
            for part in [0.12, 0.12, 0.13, 0.17, 0.18, 0.28] {
                let deep = part * high;
                if down >= from && down < from + deep {
                    let w = down - from;
                    c = gap(c, w, pv);
                    // A handle of light metal the whole width, at the top of the drawer.
                    c = handle(c, s - long / 2.0, 0.028 - w, [long / 2.0 - 0.035, 0.010], p);
                }
                from += deep;
            }
            gap(gap(c, s - 0.022, ps), s - long + 0.022, ps)
        }
        Face::Desk if front => {
            let deep = high / 3.0;
            let w = v.rem_euclid(deep);
            let c = timber(base, along, up, p, odd);
            let c = gap(gap(gap(c, w, pv), s - 0.012, ps), s - long + 0.012, ps);
            handle(gap(c, w - deep, pv), s - long / 2.0, w - deep * 0.68, [0.055, 0.008], p)
        }
        Face::Kitchen if front => {
            let (u, drawer) = (s.rem_euclid(0.6), v > high - 0.17);
            let pale = base[2] > 150.0;
            let c = if pale { times(base, 0.95 + 0.08 * cloud(s / 0.5 + odd, v / 0.5, fine / 0.5)) } else { timber(base, along, up, p, odd) };
            let mut c = gap(gap(gap(c, u - 0.004, ps), u - 0.596, ps), v - high + 0.17, pv);
            c = gap(gap(c, v - 0.008, pv), v - high + 0.008, pv);
            let grime = (1.0 - (u - 0.3).hypot(v - high + 0.2) / 0.25).clamp(0.0, 1.0) * cloud(s / 0.04, v / 0.04, fine / 0.04);
            c = mix(c, [104.0, 88.0, 62.0], grime * 0.45);
            if drawer { handle(c, u - 0.3, v - high + 0.08, [0.075, 0.008], p) } else {
                let left = (s / 0.6) as i32 % 2 == 0;
                let c = times(c, 1.0 - 0.22 * line((u - 0.3).abs().max((v - (high - 0.17) / 2.0).abs() * 0.6) - 0.2, 0.004, fine));
                handle(c, if left { u - 0.53 } else { u - 0.07 }, v - high + 0.28, [0.009, 0.06], p)
            }
        }
        Face::Cupboards if front => {
            let u = s.rem_euclid(0.45);
            let c = if base[2] > 150.0 { times(base, 0.94 + 0.1 * cloud(s / 0.5 + odd, v / 0.5, fine / 0.5)) } else { timber(base, along, up, p, odd) };
            let c = gap(gap(gap(c, u - 0.004, ps), u - 0.446, ps), v - 0.012, pv);
            let c = times(c, 1.0 - 0.25 * line((u - 0.225).abs().max((v - high / 2.0).abs() * 0.75) - 0.165, 0.004, fine));
            handle(c, if (s / 0.45) as i32 % 2 == 0 { u - 0.40 } else { u - 0.05 }, v - 0.09, [0.008, 0.045], p)
        }
        Face::Tiles if front => {
            let (a, b) = ((s / 0.15).floor(), (v / 0.15).floor());
            let c = times(base, 0.93 + 0.12 * die(a + 17.0 * b));
            let c = mix(c, [128.0, 122.0, 108.0], line(s.rem_euclid(0.15), 0.004, ps).max(line(v.rem_euclid(0.15), 0.004, pv)));
            // A cracked one here and there, and the shine of the glaze.
            let c = if die(a * 31.0 + b) > 0.92 { times(c, 1.0 - 0.35 * line(s.rem_euclid(0.15) - v.rem_euclid(0.15), 0.002, fine)) } else { c };
            mix(c, [238.0, 238.0, 232.0], 0.25 * line(s.rem_euclid(0.15) + v.rem_euclid(0.15) - 0.2, 0.012, fine))
        }
        Face::Sink | Face::Stove => {
            let brushed = times(base, 0.92 + 0.16 * cloud(s / 0.25 + odd, v / 0.01, fine / 0.05));
            if !top {
                return brushed;
            }
            let (x, y) = (s - long / 2.0, v - high / 2.0);
            if face == Face::Sink {
                let (w, h) = (long * 0.36, high * 0.34);
                let inside = plate(x, y, [w, h], p);
                let depth = times(base, 0.55 + 0.25 * ((x / w + y / h) * 0.5 + 0.5).clamp(0.0, 1.0));
                let c = mix(mix(brushed, CHROME, plate(x, y, [w + 0.02, h + 0.02], p)), depth, inside);
                mix(c, DARK, line(x.hypot(y), 0.022, fine))
            } else {
                let c = brushed;
                let (a, b) = (x.abs() - long * 0.24, y.abs() - high * 0.22);
                let r = a.hypot(b);
                let c = mix(c, DARK, line(r, 0.085, fine));
                let c = mix(c, [86.0, 84.0, 80.0], line(r - 0.05, 0.012, fine).max(line(r, 0.022, fine)));
                // The bars that hold a pot.
                mix(c, [30.0, 30.0, 30.0], (line(a, 0.006, fine) + line(b, 0.006, fine)).min(1.0) * line(r, 0.095, fine))
            }
        }
        Face::Dispenser if front => {
            let x = s - long / 2.0;
            let mut c = enamel(base, along, up, p, odd);
            // The niche with two taps, red and blue.
            c = mix(c, times(base, 0.5), plate(x, v - high * 0.74, [long * 0.40, high * 0.11], p));
            for (off, ink) in [(-0.06, [182.0, 46.0, 38.0]), (0.06, [46.0, 86.0, 176.0])] {
                c = mix(c, ink, plate(x - off, v - high * 0.80, [0.022, 0.028], p));
                c = mix(c, CHROME, plate(x - off, v - high * 0.74, [0.009, 0.022], p));
            }
            let grid = line((s / 0.018).fract() * 0.018 - 0.009, 0.004, ps);
            c = mix(c, mix(CHROME, DARK, grid), plate(x, v - high * 0.62, [long * 0.40, 0.016], p));
            c = gap(gap(gap(c, v - high * 0.52, pv), s - 0.03, ps), s - long + 0.03, ps);
            c = handle(c, x, v - high * 0.46, [0.045, 0.007], p);
            if v < 0.16 { mix(c, times(c, 0.3), line((v / 0.03).fract() * 0.03 - 0.015, 0.005, pv) * line(x, long * 0.3, ps)) } else { c }
        }
        Face::Pegboard => {
            let c = times(base, 0.9 + 0.2 * cloud(s / 0.4 + odd, v / 0.4, fine / 0.4));
            let hole = (s.rem_euclid(0.06) - 0.03).hypot(v.rem_euclid(0.06) - 0.03);
            let c = mix(c, times(c, 0.35), line(hole, 0.006, fine));
            times(c, 1.0 - 0.4 * line(s.min(long - s).min(v).min(high - v) - 0.012, 0.012, fine))
        }
        Face::Bench => {
            let mut c = timber(base, along, up, p, odd);
            if !top {
                return c;
            }
            // Planks side by side, cuts of saw and chisel, and oil that soaked in.
            c = times(c, 1.0 - 0.45 * line(v.rem_euclid(0.17), 0.003, pv));
            for k in 0..14 {
                let k = k as f32;
                let (a, b, lean) = (die(k) * long, die(k + 20.0) * high, die(k + 40.0) - 0.5);
                let off = (v - b) - (s - a) * lean;
                c = mix(c, times(c, 0.5), line(off, 0.0018, fine) * line(s - a, 0.05 + 0.07 * die(k + 60.0), fine));
            }
            for k in 0..4 {
                let k = k as f32;
                let r = (s - die(k + 70.0) * long).hypot((v - die(k + 80.0) * high) * 1.4);
                c = mix(c, [46.0, 36.0, 24.0], (1.0 - r / (0.06 + 0.1 * die(k + 90.0))).clamp(0.0, 1.0) * 0.8);
            }
            c
        }
        Face::Keys => {
            if !top {
                return times(base, 1.0);
            }
            let (x, y) = (s.rem_euclid(0.028), v.rem_euclid(0.03));
            let key = plate(x - 0.014, y - 0.015, [0.010, 0.011], p) * plate(s - long / 2.0, v - high / 2.0, [long / 2.0 - 0.012, high / 2.0 - 0.012], p);
            mix(base, times(base, 2.0), key)
        }
        Face::Binders if front => {
            let shelf = high / 4.0;
            let (row, w) = ((v / shelf).floor(), v.rem_euclid(shelf));
            let back = times(base, 0.28);
            let mut c = back;
            let (k, u) = (((s + 0.013 * row) / 0.062).floor(), (s + 0.013 * row).rem_euclid(0.062));
            let tall = shelf * (0.62 + 0.18 * die(k * 5.0 + row));
            if die(k + 31.0 * row) > 0.14 && w > 0.03 && w < 0.03 + tall {
                const BACKS: [C; 5] = [[40.0, 60.0, 100.0], [120.0, 44.0, 40.0], [52.0, 52.0, 56.0], [62.0, 96.0, 70.0], [170.0, 150.0, 104.0]];
                let of = BACKS[(die(k + 7.0 * row) * 5.0) as usize % 5];
                c = times(of, 1.0 - 0.5 * line(u, 0.004, ps).max(line(u - 0.062, 0.004, ps)));
                c = mix(c, PAPER, plate(u - 0.031, w - 0.03 - tall * 0.65, [0.019, 0.045], p));
                c = mix(c, DARK, line((u - 0.031).hypot(w - 0.03 - tall * 0.18), 0.010, fine));
            }
            // The shelf itself.
            let c = mix(c, times(base, 0.85), line(w - 0.015, 0.014, pv));
            gap(gap(c, s - 0.012, ps), s - long + 0.012, ps)
        }
        Face::Canister => {
            let c = steel();
            if !front {
                return c;
            }
            let (x, y) = (s - long / 2.0, v - high / 2.0);
            let cross = line(x * (high / long) - y, 0.008, fine).max(line(x * (high / long) + y, 0.008, fine)) * plate(x, y, [long * 0.34, high * 0.30], p);
            let c = mix(c, times(c, 1.35), cross);
            times(c, 1.0 - 0.45 * line(x.abs().max(y.abs() * long / high) - long * 0.38, 0.006, fine))
        }
        Face::Bowl => {
            let c = times(base, 0.94 + 0.08 * cloud(s / 0.3 + odd, v / 0.3, fine / 0.3));
            if !top {
                // The streak that water leaves under the rim.
                let streak = ((cloud(s / 0.05 + odd, 0.5, ps / 0.05) - 0.55) * 4.0).clamp(0.0, 1.0) * (v / high);
                return mix(c, [150.0, 126.0, 92.0], streak * 0.5);
            }
            let (x, y) = (s - long / 2.0, v - high / 2.0);
            let (w, h) = ((long / 2.0 - 0.07).max(0.05), (high / 2.0 - 0.07).max(0.05));
            let deep = mix(times(c, 0.62), times(c, 0.86), (x / w * 0.5 + 0.5).clamp(0.0, 1.0));
            let c = mix(c, deep, plate(x, y, [w, h], p));
            mix(c, RUST, line((x - w * 0.6).hypot(y), 0.025, fine))
        }
        Face::Pallet => {
            let c = timber(base, along, up, p, odd);
            if !top {
                return times(c, 0.9 - 0.3 * line(s.rem_euclid(0.2) - 0.1, 0.003, ps));
            }
            // Boards with gaps, and the nails in them.
            let (a, across) = if long >= high { (v, high) } else { (s, long) };
            let (u, b) = (a.rem_euclid(across / 5.0), if long >= high { s } else { v });
            let c = mix(c, [38.0, 30.0, 22.0], line(u, 0.012, fine));
            mix(c, DARK, plate(b.rem_euclid(0.4) - 0.06, u - across / 10.0, [0.006, 0.006], [fine, fine]))
        }
        // The other sides of what has relief on its front.
        Face::Desk | Face::Kitchen | Face::Cupboards => if base[2] > 150.0 { steel() } else { timber(base, along, up, p, odd) },
        Face::Tiles | Face::Filing | Face::Doors | Face::Lockers | Face::Tools | Face::Dispenser | Face::Binders => steel(),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The things themselves: boxes in `all`, and what is round or aslant in `sketch`.

fn side(all: &mut Vec<Part>, x: [f32; 2], z: [f32; 2], y: [f32; 2], face: Face, c: C, thin: bool) {
    all.push(Part(x, z, y, Stuff::Face(face), c, thin));
}

/// A filing cabinet of four drawers; one in three has a drawer pulled out, full of folders.
pub(super) fn filing(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let c = STEELS[dice.below(4) as usize];
    side(all, [0.02, 0.45], [0.02, 0.57], [0.0, 0.06], Face::Enamel, times(c, 0.5), false);
    side(all, [0.0, 0.47], [0.0, 0.60], [0.06, 1.30], Face::Filing, c, false);
    side(all, [-0.01, 0.48], [0.0, 0.62], [1.30, 1.325], Face::Enamel, times(c, 1.08), false);
    if dice.below(3) == 0 {
        let (k, out) = (dice.below(3), dice.range_f32(0.13, 0.24));
        let y = 0.06 + k as f32 * 0.31;
        side(all, [0.018, 0.452], [0.60, 0.60 + out], [y + 0.012, y + 0.27], Face::Enamel, times(c, 1.03), true);
        // Its front with handle and label, and folders standing in it.
        sketch.cube([0.012, y + 0.008, 0.60 + out], [0.458, y + 0.30, 0.62 + out], metal(times(c, 1.05)));
        sketch.tube([0.16, y + 0.17, 0.64 + out], [0.31, y + 0.17, 0.64 + out], 0.012, metal(CHROME));
        sketch.cube([0.185, y + 0.215, 0.622 + out], [0.285, y + 0.255, 0.626 + out], printed(PAPER, DARK, 5));
        let mut z = 0.625;
        while z < 0.59 + out {
            let tall = dice.range_f32(0.27, 0.315);
            sketch.cube([0.04, y + 0.2, z], [0.43, y + tall, z + 0.012], plain([[196.0, 170.0, 112.0], PAPER, [118.0, 142.0, 120.0]][dice.below(3) as usize]));
            z += dice.range_f32(0.028, 0.045);
        }
    }
    // Something was left on top of it.
    if dice.below(2) == 0 {
        sketch.cube([0.06, 1.325, 0.14], [0.36, 1.35, 0.44], printed(PAPER, DARK, dice.below(99)));
        sketch.cube([0.09, 1.35, 0.16], [0.35, 1.375, 0.42], plain([120.0, 60.0, 48.0]));
    }
}

/// A steel document cabinet with two doors; now and then one stands open and shows its binders.
pub(super) fn document_cabinet(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let c = STEELS[dice.below(4) as usize];
    side(all, [0.03, 0.87], [0.02, 0.39], [0.0, 0.07], Face::Enamel, times(c, 0.5), true);
    let open = dice.below(3) == 0;
    if open {
        side(all, [0.0, 0.45], [0.0, 0.42], [0.07, 1.83], Face::Enamel, c, true);
        side(all, [0.45, 0.90], [0.0, 0.40], [0.07, 1.83], Face::Binders, c, true);
        side(all, [0.90, 0.925], [0.40, 0.84], [0.09, 1.81], Face::Enamel, times(c, 0.95), true);
        // The open door's own handle.
        sketch.tube([0.87, 0.92, 0.80], [0.87, 1.04, 0.80], 0.012, metal(CHROME));
    } else {
        side(all, [0.0, 0.90], [0.0, 0.42], [0.07, 1.83], Face::Doors, c, true);
        sketch.tube([0.505, 0.94, 0.445], [0.505, 1.04, 0.445], 0.012, metal(CHROME));
        sketch.drum([0.505, 0.94, 0.42], [0.505, 0.94, 0.445], 0.016, metal(CHROME));
    }
    side(all, [-0.01, 0.91], [0.0, 0.43], [1.83, 1.855], Face::Enamel, times(c, 1.08), true);
    let mut x = 0.06;
    while x < 0.7 {
        match dice.below(4) {
            0 => {
                // A carton.
                let w = dice.range_f32(0.18, 0.28);
                sketch.cube([x, 1.855, 0.06], [x + w, 1.855 + dice.range_f32(0.10, 0.20), 0.36], of(Kind::Canvas, CARD));
                x += w + 0.06;
            }
            1 => {
                // A roll of drawings.
                sketch.drum([x, 1.89, 0.10], [x + 0.3, 1.89, 0.28], 0.032, plain(PAPER));
                x += 0.36;
            }
            _ => x += 0.25,
        }
    }
}

/// Three lockers side by side.
pub(super) fn lockers(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let c = STEELS[dice.below(4) as usize];
    for x in [0.02, 0.86] {
        for z in [0.03, 0.43] {
            side(all, [x, x + 0.04], [z, z + 0.04], [0.0, 0.10], Face::Enamel, DARK, true);
        }
    }
    side(all, [0.0, 0.92], [0.0, 0.50], [0.10, 1.82], Face::Lockers, c, true);
    side(all, [-0.01, 0.93], [0.0, 0.51], [1.82, 1.85], Face::Enamel, times(c, 0.9), true);
    if dice.below(3) == 0 {
        // A door ajar: a leaf that stands out from one of the three, and the dark behind it.
        let x = 0.307 * dice.below(3) as f32;
        sketch.cube([x + 0.012, 0.13, 0.497], [x + 0.295, 1.79, 0.503], plain([22.0, 22.0, 22.0]));
        let (a, b): (f32, f32) = (0.9, 0.14);
        let (sin, cos) = (a.sin(), a.cos());
        sketch.leaning([x + 0.012 + b * cos, 0.96, 0.505 + b * sin], [b, 0.83, 0.008], [[cos, 0.0, sin], [0.0, 1.0, 0.0], [-sin, 0.0, cos]], plain(times(c, 0.95)));
        sketch.tube([x + 0.012 + 2.0 * b * cos, 0.92, 0.53 + 2.0 * b * sin], [x + 0.012 + 2.0 * b * cos, 1.02, 0.53 + 2.0 * b * sin], 0.01, metal(CHROME));
    }
    if dice.below(2) == 0 {
        // A helmet left on top, and a bag.
        sketch.ball([0.22, 1.89, 0.24], 0.13, plain([88.0, 96.0, 66.0]));
        sketch.limb([0.52, 1.94, 0.24], [0.74, 1.93, 0.26], 0.10, 0.09, of(Kind::Canvas, [62.0, 64.0, 58.0]));
    }
}

/// A water dispenser with its blue bottle upside down.
pub(super) fn dispenser(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    side(all, [0.0, 0.31], [0.0, 0.33], [0.0, 0.98], Face::Dispenser, [200.0, 200.0, 194.0], true);
    let blue = [84.0, 140.0, 188.0];
    let water = of(Kind::Glass, blue);
    let (x, z) = (0.155, 0.165);
    sketch.drum([x, 0.98, z], [x, 1.01, z], 0.085, plain([188.0, 188.0, 182.0]));
    sketch.limb([x, 1.02, z], [x, 1.09, z], 0.035, 0.045, water);
    sketch.limb([x, 1.15, z], [x, 1.20, z], 0.07, 0.125, water);
    let full = dice.range_f32(1.22, 1.34);
    sketch.drum([x, 1.17, z], [x, full, z], 0.135, water);
    sketch.drum([x, full, z], [x, 1.37, z], 0.135, of(Kind::Glass, [156.0, 196.0, 220.0]));
    sketch.limb([x, 1.37, z], [x, 1.38, z], 0.13, 0.10, of(Kind::Glass, [156.0, 196.0, 220.0]));
    for y in [1.20, 1.28, 1.36] {
        sketch.drum([x, y, z], [x, y + 0.012, z], 0.139, of(Kind::Glass, times(blue, 0.8)));
    }
    // The tray that catches drops, the two taps, and the tube of cups at its side.
    sketch.cube([0.055, 0.585, 0.33], [0.255, 0.605, 0.39], metal(CHROME));
    sketch.cube([0.07, 0.78, 0.33], [0.12, 0.82, 0.355], plain([182.0, 46.0, 38.0]));
    sketch.cube([0.19, 0.78, 0.33], [0.24, 0.82, 0.355], plain([46.0, 86.0, 176.0]));
    sketch.drum([0.34, 0.58, 0.17], [0.34, 0.92, 0.17], 0.035, of(Kind::Glass, [214.0, 218.0, 220.0]));
    sketch.drum([0.34, 0.53, 0.17], [0.34, 0.58, 0.17], 0.03, plain(WHITE));
}

/// A tool cabinet on castors.
pub(super) fn tool_cabinet(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let c = [[152.0, 48.0, 40.0], [48.0, 82.0, 126.0], [62.0, 64.0, 66.0]][dice.below(3) as usize];
    side(all, [0.0, 0.68], [0.02, 0.46], [0.14, 0.94], Face::Tools, c, true);
    side(all, [-0.01, 0.69], [0.01, 0.48], [0.94, 0.965], Face::Enamel, DARK, true);
    for x in [0.07, 0.61] {
        for z in [0.09, 0.39] {
            sketch.drum([x - 0.022, 0.062, z], [x + 0.022, 0.062, z], 0.062, of(Kind::Rubber, [30.0, 30.0, 30.0]));
            sketch.drum([x - 0.026, 0.062, z], [x + 0.026, 0.062, z], 0.022, metal(CHROME));
            sketch.tube([x, 0.07, z], [x, 0.15, z], 0.016, metal(BARE));
        }
    }
    // The bar it is pushed by.
    for z in [0.06, 0.42] {
        sketch.tube([0.68, 0.86, z], [0.755, 0.90, z], 0.012, metal(CHROME));
    }
    sketch.tube([0.755, 0.90, 0.04], [0.755, 0.90, 0.44], 0.016, metal(CHROME));
    // Spanners and a tin on its mat.
    for k in 0..2 + dice.below(3) {
        let (x, z) = (0.08 + 0.13 * k as f32, dice.range_f32(0.10, 0.22));
        let end = [x + dice.range_f32(0.02, 0.09), 0.975, z + dice.range_f32(0.14, 0.22)];
        sketch.tube([x, 0.975, z], end, 0.009, metal(CHROME));
        sketch.ball(end, 0.022, metal(CHROME));
    }
    sketch.drum([0.56, 0.965, 0.16], [0.56, 1.08, 0.16], 0.05, metal([150.0, 120.0, 60.0]));
}

/// A board with holes over a bench: hammer, saw, spanners and pliers on their hooks.
fn tool_board(all: &mut Vec<Part>, sketch: &mut Build) {
    side(all, [0.05, 1.75], [0.0, 0.025], [1.05, 1.80], Face::Pegboard, [142.0, 116.0, 84.0], true);
    let wood = of(Kind::Timber, [168.0, 120.0, 66.0]);
    sketch.tube([0.22, 1.28, 0.045], [0.22, 1.58, 0.045], 0.016, wood);
    sketch.cube([0.14, 1.56, 0.03], [0.30, 1.62, 0.07], metal(DARK));
    sketch.leaning([0.58, 1.46, 0.035], [0.24, 0.065, 0.004], [[0.94, -0.34, 0.0], [0.34, 0.94, 0.0], [0.0, 0.0, 1.0]], metal(BARE));
    sketch.cube([0.32, 1.50, 0.028], [0.40, 1.62, 0.055], wood);
    for k in 0..4 {
        let x = 0.94 + 0.12 * k as f32;
        let low = 1.44 - 0.07 * k as f32;
        sketch.tube([x, low, 0.04], [x, 1.62, 0.04], 0.010, metal(CHROME));
        sketch.ball([x, low, 0.04], 0.026, metal(CHROME));
        sketch.ball([x, 1.62, 0.04], 0.018, metal(CHROME));
    }
    for s in [-1.0f32, 1.0] {
        sketch.tube([1.55, 1.52, 0.04], [1.55 + s * 0.05, 1.30, 0.04], 0.012, plain([166.0, 48.0, 36.0]));
        sketch.tube([1.55, 1.52, 0.04], [1.55 - s * 0.02, 1.62, 0.04], 0.010, metal(DARK));
    }
}

/// A workbench with its vice; against a wall with the board of tools over it.
pub(super) fn workbench(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build, board: bool) {
    let c = [[70.0, 90.0, 84.0], [80.0, 82.0, 86.0], [66.0, 78.0, 104.0]][dice.below(3) as usize];
    for x in [0.04, 1.70] {
        for z in [0.05, 0.63] {
            side(all, [x, x + 0.06], [z, z + 0.06], [0.0, 0.80], Face::Enamel, c, true);
        }
    }
    side(all, [0.05, 1.75], [0.07, 0.65], [0.18, 0.21], Face::Enamel, c, true);
    side(all, [0.0, 1.80], [0.0, 0.70], [0.80, 0.87], Face::Bench, TIMBER, true);
    side(all, [1.20, 1.66], [0.10, 0.67], [0.64, 0.80], Face::Desk, c, true);
    sketch.tube([1.31, 0.72, 0.69], [1.55, 0.72, 0.69], 0.011, metal(CHROME));
    // The vice at the left corner: two jaws on a foot, the screw and its bar.
    let iron = metal([62.0, 82.0, 112.0]);
    sketch.cube([0.16, 0.87, 0.50], [0.34, 0.91, 0.70], iron);
    sketch.cube([0.17, 0.91, 0.56], [0.33, 1.02, 0.62], iron);
    sketch.cube([0.17, 0.91, 0.66], [0.33, 1.02, 0.72], iron);
    sketch.cube([0.17, 1.00, 0.615], [0.33, 1.035, 0.665], metal(BARE));
    sketch.drum([0.25, 0.945, 0.72], [0.25, 0.945, 0.80], 0.028, metal(BARE));
    sketch.tube([0.18, 0.89, 0.79], [0.32, 1.00, 0.79], 0.008, metal(CHROME));
    if board {
        tool_board(all, sketch);
    }
    // What lies on it: tins, a box of screws, a rag, a length of pipe.
    sketch.drum([0.66, 0.87, 0.16], [0.66, 0.99, 0.16], 0.05, metal([150.0, 60.0, 44.0]));
    sketch.drum([0.80, 0.87, 0.20], [0.80, 0.95, 0.20], 0.04, metal(CHROME));
    sketch.cube([0.98, 0.87, 0.12], [1.22, 0.94, 0.32], of(Kind::Canvas, CARD));
    sketch.tube([0.55, 0.892, 0.45], [1.10, 0.892, 0.52], 0.022, metal(BARE));
    sketch.limb([1.34, 0.885, 0.36], [1.50, 0.89, 0.46], 0.028, 0.012, of(Kind::Cloth, [128.0, 52.0, 40.0]));
}

/// An office chair: its five feet with castors, the gas column, a seat and a curved back. Its place is the middle of its seat.
fn office_chair(all: &mut Vec<Part>, sketch: &mut Build, x: f32, z: f32, cloth: C) {
    all.push(Part([x - 0.23, x + 0.23], [z - 0.23, z + 0.21], [0.46, 0.53], Stuff::Cloth, cloth, true));
    all.push(Part([x - 0.20, x + 0.20], [z + 0.23, z + 0.28], [0.64, 1.04], Stuff::Cloth, cloth, true));
    let black = of(Kind::Rubber, [34.0, 34.0, 36.0]);
    sketch.tube([x, 0.10, z], [x, 0.30, z], 0.036, black);
    sketch.tube([x, 0.30, z], [x, 0.46, z], 0.022, metal(CHROME));
    for k in 0..5 {
        let a = k as f32 * std::f32::consts::TAU / 5.0 + 0.3;
        let end = [x + 0.28 * a.sin(), 0.075, z + 0.28 * a.cos()];
        sketch.limb([x, 0.12, z], end, 0.028, 0.018, black);
        sketch.ball([end[0], 0.035, end[2]], 0.034, black);
    }
    sketch.tube([x, 0.47, z + 0.12], [x, 0.52, z + 0.27], 0.018, black);
    sketch.tube([x, 0.52, z + 0.27], [x, 0.80, z + 0.28], 0.018, black);
    for s in [-1.0f32, 1.0] {
        sketch.tube([x + s * 0.25, 0.48, z + 0.05], [x + s * 0.27, 0.68, z + 0.06], 0.016, black);
        sketch.tube([x + s * 0.27, 0.69, z - 0.10], [x + s * 0.27, 0.69, z + 0.16], 0.024, black);
    }
}

/// An office desk with its drawers, a screen, a keyboard, a lamp and papers, and its chair.
pub(super) fn office_desk(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build, cloth: C) {
    let wood = [[152.0, 112.0, 72.0], [182.0, 176.0, 162.0], [104.0, 72.0, 48.0]][dice.below(3) as usize];
    side(all, [0.0, 1.40], [0.0, 0.70], [0.715, 0.745], Face::Desk, wood, true);
    side(all, [0.02, 0.05], [0.04, 0.66], [0.0, 0.715], Face::Desk, wood, true);
    side(all, [0.94, 1.37], [0.04, 0.66], [0.05, 0.715], Face::Desk, wood, true);
    side(all, [0.05, 0.94], [0.06, 0.08], [0.28, 0.715], Face::Desk, times(wood, 0.82), true);
    // The screen on its foot, the keyboard before it and the mouse.
    let black = plain([36.0, 38.0, 40.0]);
    sketch.cube([0.40, 0.745, 0.13], [0.62, 0.76, 0.31], black);
    sketch.cube([0.49, 0.76, 0.17], [0.53, 0.90, 0.20], black);
    all.push(Part([0.24, 0.80], [0.20, 0.235], [0.86, 1.20], Stuff::Glass, [28.0, 34.0, 42.0], true));
    sketch.cube([0.245, 0.862, 0.205], [0.795, 0.878, 0.24], black);
    side(all, [0.28, 0.72], [0.38, 0.54], [0.745, 0.765], Face::Keys, [56.0, 58.0, 60.0], true);
    sketch.ball([0.80, 0.75, 0.46], 0.028, black);
    // A lamp with two arms and a shade.
    let arm = metal([[66.0, 90.0, 74.0], [44.0, 44.0, 46.0], [140.0, 60.0, 44.0]][dice.below(3) as usize]);
    sketch.drum([1.18, 0.745, 0.14], [1.18, 0.765, 0.14], 0.075, arm);
    sketch.tube([1.18, 0.765, 0.14], [1.27, 1.00, 0.10], 0.011, arm);
    sketch.tube([1.27, 1.00, 0.10], [1.10, 1.17, 0.22], 0.011, arm);
    sketch.limb([1.11, 1.18, 0.22], [1.02, 1.08, 0.29], 0.028, 0.072, arm);
    sketch.ball([1.02, 1.08, 0.29], 0.035, plain([236.0, 224.0, 170.0]));
    // Papers, a mug with pens, and a tray of letters.
    for k in 0..2 + dice.below(4) {
        let (x, z, a) = (dice.range_f32(0.06, 0.86), dice.range_f32(0.30, 0.56), dice.range_f32(-0.6, 0.6));
        let y = 0.747 + 0.0015 * k as f32;
        sketch.leaning([x + 0.08, y, z], [0.10, 0.0015, 0.14], [[f32::cos(a), 0.0, f32::sin(a)], [0.0, 1.0, 0.0], [-f32::sin(a), 0.0, f32::cos(a)]], printed(PAPER, DARK, k * 13));
    }
    let mug = [[170.0, 60.0, 48.0], [60.0, 96.0, 140.0], WHITE][dice.below(3) as usize];
    sketch.drum([0.15, 0.745, 0.18], [0.15, 0.85, 0.18], 0.042, plain(mug));
    for k in 0..3 {
        let lean = (k as f32 - 1.0) * 0.03;
        sketch.tube([0.15, 0.80, 0.18], [0.15 + lean, 0.94, 0.17 - lean * 0.5], 0.005, plain([[40.0, 60.0, 130.0], [40.0, 40.0, 40.0], [180.0, 140.0, 40.0]][k]));
    }
    for y in [0.745, 0.82] {
        sketch.cube([1.06, y, 0.38], [1.32, y + 0.012, 0.62], plain([70.0, 72.0, 76.0]));
        sketch.cube([1.08, y + 0.012, 0.40], [1.30, y + 0.028, 0.60], printed(PAPER, DARK, 3));
    }
    office_chair(all, sketch, 0.50, 0.90, cloth);
}

/// A row of a kitchen: a sink, a stove and a free place, tiles behind and cupboards over them.
pub(super) fn kitchen_row(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let front = [WHITE, [150.0, 112.0, 74.0], [142.0, 164.0, 150.0]][dice.below(3) as usize];
    let steel = [158.0, 156.0, 150.0];
    side(all, [0.02, 1.78], [0.0, 0.52], [0.0, 0.09], Face::Enamel, DARK, false);
    side(all, [0.0, 1.80], [0.0, 0.57], [0.09, 0.86], Face::Kitchen, front, false);
    side(all, [0.0, 0.62], [0.0, 0.60], [0.86, 0.90], Face::Sink, steel, false);
    side(all, [0.62, 1.22], [0.0, 0.60], [0.86, 0.90], Face::Stove, steel, false);
    side(all, [1.22, 1.80], [0.0, 0.60], [0.86, 0.90], Face::Bench, TIMBER, false);
    side(all, [0.0, 1.80], [0.0, 0.012], [0.90, 1.45], Face::Tiles, [202.0, 204.0, 190.0], true);
    side(all, [0.0, 1.80], [0.0, 0.32], [1.45, 2.08], Face::Cupboards, front, true);
    // The tap over the sink, the knobs of the stove, a pot, a kettle, plates in a rack.
    let chrome = metal(CHROME);
    sketch.tube([0.31, 0.90, 0.09], [0.31, 1.14, 0.09], 0.018, chrome);
    sketch.tube([0.31, 1.14, 0.09], [0.31, 1.15, 0.24], 0.015, chrome);
    sketch.tube([0.31, 1.15, 0.24], [0.31, 1.09, 0.26], 0.013, chrome);
    for x in [0.23, 0.39] {
        sketch.drum([x, 0.90, 0.09], [x, 0.96, 0.09], 0.022, chrome);
    }
    for k in 0..4 {
        let x = 0.70 + 0.14 * k as f32;
        sketch.drum([x, 0.80, 0.57], [x, 0.80, 0.60], 0.022, plain([34.0, 34.0, 36.0]));
    }
    let pot = metal([[120.0, 44.0, 36.0], [148.0, 150.0, 148.0], [52.0, 70.0, 100.0]][dice.below(3) as usize]);
    sketch.drum([0.78, 0.90, 0.17], [0.78, 1.04, 0.17], 0.105, pot);
    sketch.drum([0.78, 1.04, 0.17], [0.78, 1.055, 0.17], 0.11, metal(BARE));
    sketch.ball([0.78, 1.075, 0.17], 0.022, plain(DARK));
    sketch.tube([0.88, 1.00, 0.17], [0.99, 1.02, 0.17], 0.012, plain(DARK));
    sketch.limb([1.40, 0.97, 0.20], [1.40, 1.07, 0.20], 0.085, 0.055, metal(BARE));
    sketch.tube([1.40, 1.07, 0.12], [1.40, 1.14, 0.20], 0.009, plain(DARK));
    sketch.tube([1.40, 1.14, 0.20], [1.40, 1.07, 0.28], 0.009, plain(DARK));
    for k in 0..dice.below(5) {
        let x = 1.56 + 0.045 * k as f32;
        sketch.drum([x, 1.01, 0.16], [x + 0.014, 1.01, 0.16], 0.11, plain(WHITE));
    }
}

/// A steel rack of a store, with cartons and tins on its boards.
pub(super) fn rack(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let c = [[92.0, 100.0, 110.0], [136.0, 138.0, 136.0], [80.0, 104.0, 86.0]][dice.below(3) as usize];
    for x in [0.0, 1.26] {
        for z in [0.02, 0.41] {
            side(all, [x, x + 0.04], [z, z + 0.04], [0.0, 2.0], Face::Post, c, true);
        }
    }
    let boards = [0.14, 0.72, 1.30, 1.90];
    for (k, y) in boards.into_iter().enumerate() {
        side(all, [0.01, 1.29], [0.02, 0.45], [y, y + 0.035], Face::Enamel, times(c, 1.05), true);
        let mut x = 0.06;
        // The top board holds little.
        while x < 1.15 {
            let what = dice.below(if k == 3 { 7 } else { 6 });
            match what {
                0 | 1 => {
                    let (w, h, z) = (dice.range_f32(0.22, 0.46), dice.range_f32(0.15, if k == 3 { 0.24 } else { 0.42 }), dice.range_f32(0.04, 0.09));
                    let w = w.min(1.24 - x);
                    all.push(Part([x, x + w], [z, z + dice.range_f32(0.28, 0.35)], [y + 0.035, y + 0.035 + h], Stuff::Card, times(CARD, dice.range_f32(0.85, 1.12)), true));
                    x += w + 0.03;
                }
                2 => {
                    let r = dice.range_f32(0.045, 0.085);
                    let tin = [[150.0, 150.0, 146.0], [142.0, 60.0, 46.0], [70.0, 106.0, 80.0], [180.0, 146.0, 60.0]][dice.below(4) as usize];
                    for row in 0..1 + dice.below(2) {
                        let z = 0.30 - row as f32 * 2.1 * r;
                        sketch.drum([x + r, y + 0.035, z], [x + r, y + 0.035 + 2.2 * r, z], r, metal(tin));
                        sketch.drum([x + r, y + 0.035 + 0.5 * r, z], [x + r, y + 0.035 + 1.5 * r, z], r * 1.02, printed(PAPER, times(tin, 0.6), dice.below(40)));
                        sketch.drum([x + r, y + 0.035 + 2.2 * r, z], [x + r, y + 0.035 + 2.3 * r, z], r * 0.9, metal(BARE));
                    }
                    x += 2.0 * r + 0.04;
                }
                3 => {
                    // A coil of hose or cable.
                    let (cx, cy) = (x + 0.14, y + 0.07);
                    let ink = [[34.0, 34.0, 34.0], [190.0, 100.0, 40.0]][dice.below(2) as usize];
                    for n in 0..10 {
                        let (a, b) = (n as f32 * 0.628, (n + 1) as f32 * 0.628);
                        sketch.tube([cx + 0.13 * a.cos(), cy, 0.23 + 0.13 * a.sin()], [cx + 0.13 * b.cos(), cy, 0.23 + 0.13 * b.sin()], 0.03, of(Kind::Rubber, ink));
                    }
                    x += 0.34;
                }
                4 => {
                    // A jerrycan.
                    let ink = [[84.0, 100.0, 62.0], [150.0, 46.0, 40.0]][dice.below(2) as usize];
                    let h = if k == 3 { 0.28 } else { 0.36 };
                    side(all, [x, x + 0.16], [0.08, 0.40], [y + 0.035, y + 0.035 + h], Face::Canister, ink, true);
                    sketch.tube([x + 0.08, y + 0.06 + h, 0.16], [x + 0.08, y + 0.06 + h, 0.32], 0.016, metal(ink));
                    x += 0.20;
                }
                _ => x += dice.range_f32(0.12, 0.3),
            }
        }
    }
    // The braces that cross at its back, and the lip of every board.
    for (a, b) in [([0.04, 0.16, 0.012], [1.26, 1.90, 0.012]), ([1.26, 0.16, 0.012], [0.04, 1.90, 0.012])] {
        sketch.tube(a, b, 0.008, metal(times(c, 0.8)));
    }
    for y in boards {
        sketch.tube([0.01, y + 0.012, 0.452], [1.29, y + 0.012, 0.452], 0.014, metal(times(c, 1.15)));
    }
}

/// Two or three pallets on one another, sometimes with a carton or a sack on them.
pub(super) fn pallets(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let n = 2 + dice.below(3);
    for k in 0..n {
        let y = 0.145 * k as f32;
        let (x, wood) = (dice.range_f32(0.0, 0.05), times([160.0, 130.0, 88.0], dice.range_f32(0.78, 1.1)));
        for z in [0.0, 0.35, 0.70] {
            side(all, [x, x + 1.15], [z + 0.02, z + 0.12], [y, y + 0.10], Face::Pallet, times(wood, 0.8), true);
        }
        side(all, [x, x + 1.15], [0.02, 0.82], [y + 0.10, y + 0.145], Face::Pallet, wood, true);
    }
    let y = 0.145 * n as f32;
    match dice.below(3) {
        0 => {
            all.push(Part([0.10, 0.60], [0.15, 0.62], [y, y + 0.34], Stuff::Card, CARD, true));
            all.push(Part([0.66, 1.05], [0.20, 0.55], [y, y + 0.26], Stuff::Card, times(CARD, 0.9), true));
        }
        1 => {
            let sack = of(Kind::Drab, [146.0, 128.0, 92.0]);
            for (x, z, turn) in [(0.34, 0.27, 0.0), (0.80, 0.30, 0.02), (0.55, 0.57, -0.02)] {
                sketch.egg([x, y + 0.08, z + turn], [0.25, 0.09, 0.16], sack);
                sketch.egg([x - 0.04, y + 0.11, z + turn], [0.16, 0.08, 0.12], sack);
            }
        }
        _ => sketch.tube([0.08, y + 0.04, 0.2], [1.1, y + 0.04, 0.45], 0.04, metal(RUST)),
    }
}

/// A heap of sacks.
pub(super) fn sacks(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let cloth = [[168.0, 150.0, 112.0], [190.0, 188.0, 176.0], [124.0, 120.0, 92.0]][dice.below(3) as usize];
    all.push(Part([0.12, 0.98], [0.10, 0.48], [0.0, 0.20], Stuff::Cloth, times(cloth, 0.85), true));
    let mut sack = |sketch: &mut Build, [x, y, z]: V, k: f32| {
        let (paint, seam) = (of(Kind::Drab, times(cloth, k * 0.92)), of(Kind::Drab, times(cloth, k * 0.74)));
        // Fat below and slumped over; its neck is pinched and flares again above the string.
        sketch.egg([x, y - 0.025, z], [0.21, 0.10, 0.17], paint);
        sketch.egg([x + dice.range_f32(-0.05, 0.05), y + 0.025, z], [0.16, 0.095, 0.135], paint);
        let tip = dice.range_f32(-0.04, 0.04);
        sketch.limb([x + 0.16, y, z], [x + 0.245, y + 0.03, z + tip], 0.07, 0.022, paint);
        sketch.limb([x + 0.245, y + 0.03, z + tip], [x + 0.31, y + 0.07, z + tip * 2.0], 0.02, 0.05, paint);
        sketch.tube([x + 0.245, y + 0.0, z + tip], [x + 0.245, y + 0.062, z + tip], 0.012, of(Kind::Wood, [96.0, 70.0, 40.0]));
        // The seam along its top, and the creases where it sags.
        sketch.tube([x - 0.17, y + 0.07, z], [x, y + 0.118, z], 0.009, seam);
        sketch.tube([x, y + 0.118, z], [x + 0.17, y + 0.075, z], 0.009, seam);
        for s in [-1.0f32, 1.0] {
            sketch.tube([x - 0.08, y + 0.035, z + s * 0.155], [x + 0.07, y - 0.03, z + s * 0.17], 0.007, seam);
        }
    };
    sack(sketch, [0.30, 0.13, 0.19], 0.9);
    sack(sketch, [0.76, 0.13, 0.22], 0.8);
    sack(sketch, [0.32, 0.13, 0.43], 0.85);
    sack(sketch, [0.56, 0.32, 0.30], 0.95);
}

/// Three jerrycans on the floor.
pub(super) fn canisters(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let mut x = 0.0;
    for _ in 0..3 {
        let c = [[84.0, 100.0, 62.0], [150.0, 46.0, 40.0], [70.0, 84.0, 100.0]][dice.below(3) as usize];
        let z = dice.range_f32(0.0, 0.06);
        side(all, [x + 0.01, x + 0.19], [z, z + 0.34], [0.0, 0.40], Face::Canister, c, true);
        let m = metal(c);
        for hz in [z + 0.07, z + 0.25] {
            sketch.tube([x + 0.10, 0.40, hz], [x + 0.10, 0.455, hz], 0.012, m);
        }
        sketch.tube([x + 0.10, 0.455, z + 0.07], [x + 0.10, 0.455, z + 0.25], 0.016, m);
        sketch.tube([x + 0.10, 0.40, z + 0.30], [x + 0.10, 0.47, z + 0.34], 0.022, metal(DARK));
        x += dice.range_f32(0.24, 0.31);
    }
}

/// A bathtub with its tap.
pub(super) fn bathtub(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let white = [208.0, 206.0, 196.0];
    for x in [0.06, 1.56] {
        for z in [0.06, 0.62] {
            side(all, [x, x + 0.08], [z, z + 0.08], [0.0, 0.12], Face::Enamel, DARK, true);
        }
    }
    side(all, [0.0, 1.70], [0.0, 0.76], [0.12, 0.56], Face::Bowl, white, true);
    let chrome = metal(CHROME);
    sketch.tube([0.10, 0.56, 0.06], [0.10, 0.74, 0.06], 0.018, chrome);
    sketch.tube([0.10, 0.74, 0.06], [0.22, 0.72, 0.14], 0.015, chrome);
    sketch.tube([0.06, 0.62, 0.02], [0.14, 0.62, 0.02], 0.014, chrome);
    // A curtain rail, and half of a torn curtain.
    sketch.tube([0.0, 1.95, 0.80], [1.72, 1.95, 0.80], 0.012, chrome);
    let cloth = [[150.0, 170.0, 166.0], [186.0, 174.0, 140.0]][dice.below(2) as usize];
    for k in 0..6 {
        let x = 1.70 - 0.08 * k as f32;
        let low = if k > 3 { 1.0 } else { 0.35 };
        let turn = if k % 2 == 0 { 0.6 } else { -0.6 };
        fold(sketch, [x, 0.81], [low + 0.03 * (k % 3) as f32, 1.93], turn, [0.05, 0.03, 0.045][k % 3], times(cloth, 1.0 - 0.1 * (k % 2) as f32));
    }
}

/// A washbasin under a mirror, and a toilet beside it.
pub(super) fn basin(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let white = [210.0, 208.0, 200.0];
    side(all, [0.22, 0.34], [0.06, 0.22], [0.0, 0.72], Face::Bowl, white, true);
    side(all, [0.0, 0.56], [0.0, 0.44], [0.72, 0.86], Face::Bowl, white, true);
    all.push(Part([0.05, 0.51], [0.0, 0.015], [1.15, 1.75], Stuff::Glass, [112.0, 128.0, 134.0], true));
    sketch.cube([0.03, 1.13, 0.0], [0.53, 1.15, 0.03], metal(CHROME));
    sketch.cube([0.03, 1.75, 0.0], [0.53, 1.77, 0.03], metal(CHROME));
    let chrome = metal(CHROME);
    sketch.tube([0.28, 0.86, 0.07], [0.28, 0.98, 0.07], 0.016, chrome);
    sketch.tube([0.28, 0.98, 0.07], [0.28, 0.96, 0.18], 0.013, chrome);
    sketch.tube([0.28, 0.55, 0.05], [0.28, 0.72, 0.05], 0.022, metal(BARE));
    // The toilet: cistern, pipe, bowl and lid.
    side(all, [0.82, 1.24], [0.0, 0.18], [0.62, 0.98], Face::Bowl, white, true);
    side(all, [0.90, 1.16], [0.14, 0.44], [0.0, 0.24], Face::Bowl, times(white, 0.95), true);
    let china = plain(white);
    sketch.limb([1.03, 0.25, 0.36], [1.03, 0.36, 0.40], 0.12, 0.19, china);
    sketch.drum([1.03, 0.36, 0.40], [1.03, 0.41, 0.40], 0.20, china);
    sketch.drum([1.03, 0.41, 0.40], [1.03, 0.425, 0.40], 0.14, plain([96.0, 108.0, 104.0]));
    sketch.tube([1.03, 0.42, 0.14], [1.03, 0.64, 0.10], 0.035, metal(BARE));
    if dice.below(2) == 0 {
        sketch.drum([0.68, 0.0, 0.14], [0.68, 0.28, 0.14], 0.09, metal([120.0, 124.0, 126.0]));
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// What stands free in the middle of a large room.

fn made(f: impl FnOnce(&mut Vec<Part>, &mut Build)) -> (Vec<Part>, Build) {
    let (mut parts, mut drawn) = (Vec::new(), Build::new());
    f(&mut parts, &mut drawn);
    (parts, drawn)
}

/// Puts what another maker made into these boxes: `x0` along, from `z0` into the room, or with `turned` facing the other way with its z counted back.
fn joins(all: &mut Vec<Part>, sketch: &mut Build, (parts, drawn): (Vec<Part>, Build), x0: f32, z0: f32, turned: bool) {
    for Part(x, z, y, stuff, c, thin) in parts {
        let z = if turned { [z0 - z[1], z0 - z[0]] } else { [z0 + z[0], z0 + z[1]] };
        all.push(Part([x0 + x[0], x0 + x[1]], z, y, stuff, c, thin));
    }
    sketch.takes(drawn, [x0, 0.0, z0], turned);
}

/// Two desks back to back, each with its chair, and a low screen between them.
pub(super) fn desk_pair(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build, cloth: C) {
    let one = made(|a, s| office_desk(dice, a, s, cloth));
    joins(all, sketch, one, 0.0, 1.21, true);
    let two = made(|a, s| office_desk(dice, a, s, cloth));
    joins(all, sketch, two, 0.0, 1.23, false);
    all.push(Part([0.03, 1.37], [1.205, 1.235], [0.745, 1.18], Stuff::Cloth, times(cloth, 0.8), true));
    sketch.cube([0.02, 1.18, 1.20], [1.38, 1.20, 1.24], metal(CHROME));
}

/// A row of racks that stands free, two by two, back to back.
pub(super) fn rack_row(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    for x in [0.0, 1.32] {
        let one = made(|a, s| rack(dice, a, s));
        joins(all, sketch, one, x, 0.47, true);
        let two = made(|a, s| rack(dice, a, s));
        joins(all, sketch, two, x, 0.49, false);
    }
}

/// An engine that was taken out and stripped, on its stand, with its parts about it.
pub(super) fn engine(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    let frame = [[150.0, 46.0, 38.0], [62.0, 86.0, 120.0]][dice.below(2) as usize];
    for z in [0.22, 0.66] {
        side(all, [0.15, 1.15], [z, z + 0.07], [0.08, 0.15], Face::Enamel, frame, true);
    }
    for x in [0.18, 1.05] {
        for z in [0.22, 0.66] {
            side(all, [x, x + 0.07], [z, z + 0.07], [0.15, 0.50], Face::Enamel, frame, true);
        }
    }
    let iron = [86.0, 84.0, 80.0];
    side(all, [0.28, 1.04], [0.30, 0.66], [0.44, 0.76], Face::Enamel, iron, false);
    side(all, [0.32, 1.00], [0.36, 0.60], [0.76, 0.90], Face::Enamel, times(iron, 1.25), false);
    let (dark, bare) = (metal([56.0, 56.0, 58.0]), metal(BARE));
    // The holes of four cylinders, the pipes of the exhaust, pulleys and belts.
    for k in 0..4 {
        let x = 0.41 + 0.17 * k as f32;
        sketch.drum([x, 0.90, 0.48], [x, 0.93, 0.48], 0.062, bare);
        sketch.drum([x, 0.93, 0.48], [x, 0.933, 0.48], 0.045, plain([20.0, 18.0, 16.0]));
        sketch.tube([x, 0.72, 0.66], [x, 0.62, 0.76], 0.032, metal(RUST));
        sketch.tube([x, 0.62, 0.76], [x + 0.08, 0.50, 0.78], 0.030, metal(RUST));
    }
    sketch.drum([0.22, 0.60, 0.48], [0.28, 0.60, 0.48], 0.12, dark);
    sketch.drum([0.24, 0.80, 0.40], [0.28, 0.80, 0.40], 0.055, bare);
    sketch.tube([0.235, 0.72, 0.48], [0.25, 0.85, 0.40], 0.012, of(Kind::Rubber, [26.0, 26.0, 26.0]));
    sketch.tube([0.235, 0.48, 0.48], [0.25, 0.80, 0.34], 0.012, of(Kind::Rubber, [26.0, 26.0, 26.0]));
    sketch.drum([1.04, 0.60, 0.48], [1.10, 0.60, 0.48], 0.17, dark);
    sketch.drum([1.10, 0.60, 0.48], [1.115, 0.60, 0.48], 0.05, bare);
    // On the floor: the sump, a wheel that lies flat, a tray of bolts and spanners.
    sketch.cube([0.40, 0.002, 0.0], [0.86, 0.08, 0.18], metal([70.0, 64.0, 56.0]));
    for k in 0..14 {
        let at = |k: u32| [1.24 + 0.19 * (k as f32 * 0.4488).cos(), 0.09, 0.30 + 0.19 * (k as f32 * 0.4488).sin()];
        sketch.tube(at(k), at(k + 1), 0.082, of(Kind::Rubber, [30.0, 30.0, 30.0]));
    }
    sketch.drum([1.24, 0.02, 0.30], [1.24, 0.13, 0.30], 0.11, metal(CHROME));
    sketch.cube([0.0, 0.002, 0.66], [0.22, 0.04, 0.90], metal([120.0, 40.0, 34.0]));
    for _ in 0..10 {
        sketch.ball([dice.range_f32(0.03, 0.19), 0.05, dice.range_f32(0.70, 0.86)], 0.012, bare);
    }
    for _ in 0..3 {
        let (x, z) = (dice.range_f32(0.25, 0.9), dice.range_f32(0.80, 0.86));
        sketch.tube([x, 0.012, z], [x + 0.22, 0.012, z + dice.range_f32(-0.06, 0.06)], 0.011, bare);
    }
}

/// Cartons stacked as they were delivered, one fallen.
pub(super) fn cartons(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build) {
    for (x, z) in [(0.05, 0.05), (0.66, 0.08), (0.08, 0.64), (0.68, 0.66)] {
        if dice.below(5) == 0 {
            continue;
        }
        let mut y = 0.0;
        for _ in 0..1 + dice.below(3) {
            let (w, d, h) = (dice.range_f32(0.40, 0.54), dice.range_f32(0.38, 0.52), dice.range_f32(0.22, 0.40));
            let (dx, dz) = (dice.range_f32(-0.04, 0.04), dice.range_f32(-0.04, 0.04));
            let (lo, hi) = ([x + dx + 0.01, z + dz + 0.01], [(x + dx + w).min(1.3), (z + dz + d).min(1.3)]);
            all.push(Part([lo[0], hi[0]], [lo[1], hi[1]], [y, y + h], Stuff::Card, times(CARD, dice.range_f32(0.8, 1.15)), true));
            if dice.below(2) == 0 {
                sketch.cube([lo[0] + 0.07, y + h * 0.3, hi[1]], [lo[0] + 0.23, y + h * 0.62, hi[1] + 0.004], printed(PAPER, DARK, dice.below(99)));
            }
            y += h;
        }
    }
    sketch.leaning([1.05, 0.13, 1.38], [0.2, 0.125, 0.16], [[0.87, 0.0, 0.5], [0.0, 1.0, 0.0], [-0.5, 0.0, 0.87]], of(Kind::Canvas, CARD));
}

/// A sofa before a low table, and the television it looks at. `sofa`: its boxes, at the back.
pub(super) fn lounge(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build, sofa: Vec<Part>, cloth: C) {
    all.extend(sofa);
    // A carpet from under the sofa to before the television, with a border of another colour.
    let pile = [[116.0, 54.0, 46.0], [70.0, 82.0, 104.0], [120.0, 104.0, 74.0]][dice.below(3) as usize];
    sketch.cube([0.02, 0.0, 0.70], [1.88, 0.008, 2.34], of(Kind::Cloth, times(pile, 0.7)));
    sketch.cube([0.16, 0.008, 0.84], [1.74, 0.011, 2.20], of(Kind::Cloth, pile));
    let wood = [[120.0, 84.0, 52.0], [86.0, 60.0, 44.0], [170.0, 138.0, 98.0]][dice.below(3) as usize];
    // Cushions that have been thrown about.
    for x in [0.34, 1.52] {
        sketch.leaning([x, 0.58, 0.32], [0.17, 0.15, 0.06], [[1.0, 0.0, 0.0], [0.0, 0.96, -0.28], [0.0, 0.28, 0.96]], of(Kind::Cloth, times(cloth, 1.35)));
    }
    for x in [0.52, 1.36] {
        for z in [1.28, 1.66] {
            side(all, [x - 0.03, x + 0.03], [z - 0.03, z + 0.03], [0.0, 0.38], Face::Desk, times(wood, 0.8), true);
        }
    }
    side(all, [0.44, 1.46], [1.20, 1.74], [0.38, 0.42], Face::Bench, wood, true);
    sketch.drum([0.66, 0.42, 1.40], [0.66, 0.52, 1.40], 0.04, plain([168.0, 60.0, 48.0]));
    sketch.drum([1.22, 0.42, 1.55], [1.22, 0.445, 1.55], 0.09, metal(CHROME));
    sketch.tube([0.86, 0.455, 1.58], [1.04, 0.455, 1.50], 0.035, of(Kind::Glass, [70.0, 108.0, 64.0]));
    sketch.leaning([1.0, 0.425, 1.34], [0.14, 0.002, 0.10], [[0.9, 0.0, 0.43], [0.0, 1.0, 0.0], [-0.43, 0.0, 0.9]], printed(PAPER, DARK, 9));
    // The television on its stand.
    side(all, [0.35, 1.55], [2.38, 2.80], [0.06, 0.48], Face::Desk, times(wood, 0.9), true);
    let black = plain([30.0, 30.0, 34.0]);
    sketch.cube([0.80, 0.48, 2.50], [1.10, 0.50, 2.70], black);
    sketch.cube([0.92, 0.50, 2.58], [0.98, 0.60, 2.62], black);
    all.push(Part([0.52, 1.38], [2.56, 2.64], [0.60, 1.10], Stuff::Glass, [34.0, 40.0, 48.0], true));
    for (lo, hi) in [([0.49, 0.57], [1.41, 0.60]), ([0.49, 1.10], [1.41, 1.13]), ([0.49, 0.57], [0.52, 1.13]), ([1.38, 0.57], [1.41, 1.13])] {
        sketch.cube([lo[0], lo[1], 2.545], [hi[0], hi[1], 2.655], black);
    }
}

/// A bed that stands into the room, with a small table and its lamp beside the head. `bed`: its boxes, at the back.
pub(super) fn bed_and_table(dice: &mut Rng, all: &mut Vec<Part>, sketch: &mut Build, bed: Vec<Part>) {
    all.extend(bed);
    let wood = [[132.0, 92.0, 58.0], [98.0, 66.0, 44.0], [178.0, 170.0, 154.0]][dice.below(3) as usize];
    side(all, [0.0, 0.46], [1.06, 1.50], [0.08, 0.52], Face::Desk, wood, true);
    for x in [0.02, 0.40] {
        for z in [1.08, 1.44] {
            side(all, [x, x + 0.04], [z, z + 0.04], [0.0, 0.08], Face::Enamel, DARK, true);
        }
    }
    let brass = metal([150.0, 130.0, 96.0]);
    sketch.drum([0.20, 0.52, 1.24], [0.20, 0.54, 1.24], 0.07, brass);
    sketch.tube([0.20, 0.54, 1.24], [0.20, 0.76, 1.24], 0.012, brass);
    sketch.limb([0.20, 0.84, 1.24], [0.20, 0.76, 1.24], 0.06, 0.12, plain([206.0, 184.0, 140.0]));
    sketch.drum([0.34, 0.52, 1.36], [0.34, 0.65, 1.36], 0.03, of(Kind::Glass, [120.0, 150.0, 160.0]));
    // A blanket that hangs to the floor, and slippers.
    let cloth = of(Kind::Cloth, [[128.0, 66.0, 56.0], [88.0, 106.0, 128.0], [120.0, 120.0, 92.0]][dice.below(3) as usize]);
    sketch.limb([1.0, 0.52, 0.93], [1.16, 0.06, 1.06], 0.07, 0.04, cloth);
    sketch.limb([1.25, 0.52, 0.93], [1.30, 0.20, 1.02], 0.06, 0.03, cloth);
    for x in [0.75, 0.94] {
        sketch.limb([x, 0.035, 1.14], [x + 0.03, 0.035, 1.36], 0.04, 0.052, of(Kind::Hide, [96.0, 62.0, 40.0]));
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// What hangs on walls and stands or lies about: drawn only.

/// A radiator of ribs under a window, `long` of it, with the pipe into the floor.
pub(super) fn radiator(dice: &mut Rng, sketch: &mut Build, long: f32) {
    let c = [[190.0, 188.0, 178.0], [150.0, 156.0, 152.0], [176.0, 164.0, 134.0]][dice.below(3) as usize];
    let paint = metal(c);
    let n = (long / 0.09) as u32;
    for k in 0..n {
        let x = 0.045 + 0.09 * k as f32;
        sketch.limb([x, 0.17, 0.065], [x, 0.72, 0.065], 0.034, 0.034, paint);
    }
    for y in [0.20, 0.68] {
        sketch.tube([0.03, y, 0.065], [0.09 * n as f32 - 0.03, y, 0.065], 0.022, paint);
    }
    sketch.tube([0.03, 0.20, 0.065], [-0.07, 0.20, 0.065], 0.016, metal(BARE));
    sketch.tube([-0.07, 0.20, 0.065], [-0.07, 0.0, 0.065], 0.016, metal(BARE));
    sketch.drum([-0.07, 0.17, 0.065], [-0.07, 0.23, 0.065], 0.026, metal(RUST));
}

/// A fold of hanging cloth: a flat strip from `top` down to `low`, turned a little one way or the other.
fn fold(sketch: &mut Build, [x, z]: [f32; 2], [low, top]: [f32; 2], turn: f32, wide: f32, cloth: C) {
    let (sin, cos) = (turn.sin(), turn.cos());
    let ways = [[cos, 0.0, sin], [0.0, 1.0, 0.0], [-sin, 0.0, cos]];
    sketch.leaning([x, (low + top) / 2.0, z], [wide, (top - low) / 2.0, 0.005], ways, of(Kind::Drab, cloth));
    // The hem, thicker and darker, and the round of the fold at one edge.
    sketch.leaning([x, low + 0.03, z], [wide + 0.002, 0.03, 0.009], ways, of(Kind::Drab, times(cloth, 0.72)));
    sketch.limb([x + wide * cos, top, z + wide * sin], [x + wide * cos, low, z + wide * sin], wide * 0.25, wide * 0.4, of(Kind::Drab, times(cloth, 1.12)));
}

/// Curtains at both sides of a window `wide` metres across, or blinds in it. `x` 0 is its left edge.
pub(super) fn curtains(dice: &mut Rng, sketch: &mut Build, wide: f32) {
    let rod = metal([96.0, 80.0, 58.0]);
    sketch.tube([-0.22, 2.30, 0.07], [wide + 0.22, 2.30, 0.07], 0.012, rod);
    for x in [-0.22, wide + 0.22] {
        sketch.ball([x, 2.30, 0.07], 0.026, rod);
    }
    let cloth = [[128.0, 60.0, 50.0], [86.0, 104.0, 90.0], [172.0, 160.0, 128.0], [74.0, 86.0, 112.0]][dice.below(4) as usize];
    let torn = dice.below(5);
    for side in 0..2u32 {
        let low = if torn == side { dice.range_f32(1.35, 1.8) } else { dice.range_f32(0.72, 0.9) };
        let mut off = -0.19;
        for k in 0..4 {
            // No two folds are as wide as one another.
            let half = dice.range_f32(0.022, 0.052);
            off += half;
            let x = if side == 0 { off } else { wide - off };
            let turn = if k % 2 == 0 { dice.range_f32(0.35, 0.75) } else { dice.range_f32(-0.75, -0.35) };
            let low = low + dice.range_f32(0.0, 0.06);
            // One corner has come off its rings and hangs.
            if k == 3 && torn != 4 && side == (torn + 1) % 2 {
                fold(sketch, [x, 0.08], [low, 1.62], turn, half, times(cloth, 0.9));
                sketch.leaning([x + if side == 0 { 0.06 } else { -0.06 }, 1.58, 0.09], [0.11, 0.05, 0.006], [[0.8, if side == 0 { -0.6 } else { 0.6 }, 0.0], [if side == 0 { 0.6 } else { -0.6 }, 0.8, 0.0], [0.0, 0.0, 1.0]], of(Kind::Drab, times(cloth, 1.08)));
            } else {
                fold(sketch, [x, 0.07], [low, 2.29], turn, half, times(cloth, 1.0 - 0.1 * (k % 2) as f32));
                sketch.ball([x, 2.30, 0.07], 0.018, rod);
            }
            off += half * 0.85;
        }
    }
}

pub(super) fn blinds(dice: &mut Rng, sketch: &mut Build, wide: f32) {
    let c = [[196.0, 192.0, 176.0], [150.0, 152.0, 146.0]][dice.below(2) as usize];
    let slat = plain(c);
    sketch.cube([-0.04, 2.18, 0.0], [wide + 0.04, 2.25, 0.07], metal(times(c, 0.8)));
    // Let down part of the way, and some slats have slipped.
    let n = 3 + dice.below(5);
    for k in 0..n {
        let y = 2.15 - 0.065 * k as f32;
        let slip = if dice.below(6) == 0 { dice.range_f32(-0.06, 0.06) } else { 0.0 };
        let half = wide / 2.0;
        let (a, b) = (slip / wide, 1.0);
        let long = f32::hypot(a, b);
        sketch.leaning([half, y + slip / 2.0, 0.035], [half, 0.022, 0.003], [[b / long, a / long, 0.0], [-a / long, b / long, 0.0], [0.0, 0.0, 1.0]], slat);
    }
    for x in [0.15, wide - 0.15] {
        sketch.tube([x, 2.2, 0.045], [x, 2.15 - 0.065 * n as f32, 0.045], 0.004, plain(DARK));
    }
}

/// A framed picture, its lower left corner at x 0, y 0: a hill under a sky, as any of them.
pub(super) fn picture(dice: &mut Rng, sketch: &mut Build) {
    let (w, h) = (dice.range_f32(0.42, 0.85), dice.range_f32(0.32, 0.55));
    let frame = of(Kind::Timber, [[118.0, 84.0, 48.0], [44.0, 38.0, 32.0], [168.0, 138.0, 76.0]][dice.below(3) as usize]);
    for (a, b) in [([-0.035, -0.035], [w + 0.035, 0.0]), ([-0.035, h], [w + 0.035, h + 0.035]), ([-0.035, 0.0], [0.0, h]), ([w, 0.0], [w + 0.035, h])] {
        sketch.cube([a[0], a[1], 0.0], [b[0], b[1], 0.03], frame);
    }
    let sky = [[150.0, 172.0, 196.0], [190.0, 160.0, 130.0], [170.0, 176.0, 172.0]][dice.below(3) as usize];
    let land = [[84.0, 100.0, 60.0], [128.0, 104.0, 66.0], [70.0, 84.0, 96.0]][dice.below(3) as usize];
    let waist = h * dice.range_f32(0.35, 0.55);
    sketch.cube([0.0, waist, 0.0], [w, h, 0.012], plain(sky));
    sketch.cube([0.0, 0.0, 0.0], [w, waist, 0.012], plain(land));
    sketch.leaning([w * 0.38, waist, 0.012], [w * 0.16, w * 0.09, 0.002], [[0.86, 0.5, 0.0], [-0.5, 0.86, 0.0], [0.0, 0.0, 1.0]], plain(times(land, 0.8)));
    sketch.drum([w * 0.74, h * 0.76, 0.010], [w * 0.74, h * 0.76, 0.016], h * 0.08, plain([232.0, 222.0, 188.0]));
}

/// A calendar on a nail: a picture over, the days under it. Its lower left corner is at x 0, y 0.
pub(super) fn calendar(dice: &mut Rng, sketch: &mut Build) {
    sketch.cube([0.0, 0.36, 0.0], [0.34, 0.56, 0.008], plain([[96.0, 132.0, 160.0], [160.0, 96.0, 70.0], [92.0, 120.0, 82.0]][dice.below(3) as usize]));
    sketch.cube([0.0, 0.0, 0.0], [0.34, 0.36, 0.008], printed(WHITE, DARK, dice.below(99)));
    sketch.cube([0.0, 0.30, 0.008], [0.34, 0.35, 0.010], plain([166.0, 44.0, 36.0]));
    sketch.ball([0.17, 0.57, 0.012], 0.012, metal(DARK));
    // A day is ringed.
    let (x, y) = (dice.range_f32(0.05, 0.29), dice.range_f32(0.05, 0.24));
    for k in 0..8 {
        let at = |k: u32| [x + 0.022 * (k as f32 * 0.785).cos(), y + 0.022 * (k as f32 * 0.785).sin(), 0.011];
        sketch.tube(at(k), at(k + 1), 0.004, plain([182.0, 40.0, 32.0]));
    }
}

/// A shelf on two brackets with files and jars, its middle at x 0, its board at y 0.
pub(super) fn wall_shelf(dice: &mut Rng, sketch: &mut Build) {
    let wood = of(Kind::Timber, [[152.0, 112.0, 72.0], [104.0, 72.0, 48.0]][dice.below(2) as usize]);
    sketch.cube([-0.55, 0.0, 0.0], [0.55, 0.028, 0.24], wood);
    for x in [-0.42, 0.42] {
        sketch.tube([x, -0.18, 0.012], [x, 0.0, 0.012], 0.01, metal(DARK));
        sketch.tube([x, -0.17, 0.012], [x, -0.004, 0.2], 0.01, metal(DARK));
    }
    let mut x = -0.52;
    while x < 0.42 {
        match dice.below(4) {
            0 | 3 => {
                let tall = dice.range_f32(0.24, 0.30);
                sketch.cube([x, 0.028, 0.02], [x + 0.06, 0.028 + tall, 0.22], of(Kind::Canvas, [[40.0, 60.0, 100.0], [120.0, 44.0, 40.0], [52.0, 52.0, 56.0], [170.0, 150.0, 104.0]][dice.below(4) as usize]));
                sketch.cube([x + 0.012, 0.15, 0.22], [x + 0.048, 0.22, 0.224], plain(PAPER));
                x += 0.068;
            }
            1 => {
                sketch.drum([x + 0.06, 0.028, 0.12], [x + 0.06, 0.17, 0.12], 0.05, of(Kind::Glass, [150.0, 150.0, 120.0]));
                sketch.drum([x + 0.06, 0.17, 0.12], [x + 0.06, 0.19, 0.12], 0.052, metal(RUST));
                x += 0.14;
            }
            _ => x += 0.09,
        }
    }
}

/// A lamp on the wall that does not burn: its plate, arm and shade. Its middle is at x 0, y 0.
pub(super) fn wall_lamp(sketch: &mut Build) {
    let brass = metal([150.0, 124.0, 76.0]);
    sketch.cube([-0.05, -0.08, 0.0], [0.05, 0.08, 0.018], brass);
    sketch.tube([0.0, -0.03, 0.018], [0.0, 0.0, 0.13], 0.012, brass);
    sketch.tube([0.0, 0.0, 0.13], [0.0, 0.06, 0.13], 0.012, brass);
    sketch.limb([0.0, 0.17, 0.13], [0.0, 0.08, 0.13], 0.06, 0.105, plain([208.0, 196.0, 160.0]));
    sketch.ball([0.0, 0.07, 0.13], 0.035, plain([236.0, 230.0, 204.0]));
}

/// Pipes along a wall under the ceiling with their clips, one coming down at the end with its valve; or a cable duct with its box.
pub(super) fn pipes(dice: &mut Rng, sketch: &mut Build, long: f32, ceiling: f32) {
    let y = ceiling - 0.14;
    let iron = metal([[128.0, 120.0, 104.0], [96.0, 112.0, 100.0], [150.0, 148.0, 140.0]][dice.below(3) as usize]);
    if dice.below(3) == 0 {
        sketch.cube([0.0, y + 0.02, 0.0], [long, y + 0.10, 0.05], metal([188.0, 184.0, 170.0]));
        sketch.tube([0.3, y + 0.02, 0.025], [0.3, 1.5, 0.025], 0.014, plain([40.0, 40.0, 40.0]));
        sketch.cube([0.22, 1.36, 0.0], [0.38, 1.54, 0.06], metal([120.0, 124.0, 128.0]));
        return;
    }
    sketch.tube([0.0, y, 0.06], [long, y, 0.06], 0.032, iron);
    sketch.tube([0.0, y - 0.10, 0.045], [long, y - 0.10, 0.045], 0.018, metal(RUST));
    let mut x = 0.25;
    while x < long {
        sketch.cube([x - 0.02, y - 0.13, 0.0], [x + 0.02, y + 0.045, 0.028], metal(DARK));
        x += 1.4;
    }
    let down = long - 0.06;
    sketch.tube([down, y, 0.06], [down, 0.0, 0.06], 0.032, iron);
    for at in [0.25, y - 0.4] {
        sketch.drum([down, at, 0.06], [down, at + 0.05, 0.06], 0.046, metal(RUST));
    }
    sketch.tube([down, 1.30, 0.06], [down, 1.30, 0.13], 0.012, iron);
    for k in 0..6 {
        let at = |k: u32| [down + 0.055 * (k as f32 * 1.047).cos(), 1.30 + 0.055 * (k as f32 * 1.047).sin(), 0.13];
        sketch.tube(at(k), at(k + 1), 0.01, metal([160.0, 40.0, 34.0]));
    }
}

/// A clock whose hands stopped. Its middle is at x 0, y 0.
pub(super) fn clock(dice: &mut Rng, sketch: &mut Build) {
    sketch.drum([0.0, 0.0, 0.0], [0.0, 0.0, 0.04], 0.17, metal([[44.0, 44.0, 46.0], [150.0, 60.0, 44.0], [150.0, 130.0, 96.0]][dice.below(3) as usize]));
    sketch.drum([0.0, 0.0, 0.035], [0.0, 0.0, 0.046], 0.145, plain([222.0, 218.0, 204.0]));
    for k in 0..12 {
        let a = k as f32 * std::f32::consts::TAU / 12.0;
        sketch.ball([0.12 * a.sin(), 0.12 * a.cos(), 0.046], if k % 3 == 0 { 0.012 } else { 0.007 }, plain(DARK));
    }
    let (h, m) = (dice.range_f32(0.0, 6.28), dice.range_f32(0.0, 6.28));
    sketch.tube([0.0, 0.0, 0.052], [0.075 * h.sin(), 0.075 * h.cos(), 0.052], 0.009, plain(DARK));
    sketch.tube([0.0, 0.0, 0.058], [0.118 * m.sin(), 0.118 * m.cos(), 0.058], 0.006, plain(DARK));
}

/// A board of cork with sheets pinned to it. Its lower left corner is at x 0, y 0.
pub(super) fn notice_board(dice: &mut Rng, sketch: &mut Build) {
    sketch.cube([0.0, 0.0, 0.0], [1.0, 0.68, 0.018], of(Kind::Canvas, [166.0, 124.0, 78.0]));
    let frame = of(Kind::Timber, [104.0, 76.0, 48.0]);
    for (a, b) in [([-0.025, -0.025], [1.025, 0.0]), ([-0.025, 0.68], [1.025, 0.705]), ([-0.025, 0.0], [0.0, 0.68]), ([1.0, 0.0], [1.025, 0.68])] {
        sketch.cube([a[0], a[1], 0.0], [b[0], b[1], 0.032], frame);
    }
    let mut x = 0.05;
    while x < 0.8 {
        let (w, h, y) = (dice.range_f32(0.13, 0.22), dice.range_f32(0.18, 0.28), dice.range_f32(0.05, 0.36));
        let paper = [PAPER, WHITE, [206.0, 192.0, 120.0], [180.0, 196.0, 200.0]][dice.below(4) as usize];
        sketch.cube([x, y, 0.018], [x + w, y + h, 0.022], printed(paper, [60.0, 60.0, 70.0], dice.below(99)));
        sketch.ball([x + w / 2.0, y + h - 0.02, 0.028], 0.012, plain([[180.0, 40.0, 36.0], [44.0, 80.0, 160.0]][dice.below(2) as usize]));
        x += w + dice.range_f32(-0.02, 0.07);
    }
}

/// A fire extinguisher on its bracket, its foot at y 0.
pub(super) fn extinguisher(sketch: &mut Build) {
    let red = metal([172.0, 36.0, 30.0]);
    sketch.drum([0.0, 0.03, 0.09], [0.0, 0.47, 0.09], 0.078, red);
    sketch.limb([0.0, 0.47, 0.09], [0.0, 0.51, 0.09], 0.076, 0.034, red);
    sketch.drum([0.0, 0.0, 0.09], [0.0, 0.03, 0.09], 0.07, of(Kind::Rubber, [28.0, 28.0, 28.0]));
    sketch.drum([0.0, 0.17, 0.09], [0.0, 0.33, 0.09], 0.08, printed(PAPER, [120.0, 30.0, 26.0], 11));
    sketch.drum([0.0, 0.53, 0.09], [0.0, 0.58, 0.09], 0.028, metal(DARK));
    sketch.tube([0.0, 0.59, 0.09], [0.09, 0.62, 0.10], 0.009, metal(DARK));
    sketch.tube([0.02, 0.56, 0.11], [0.11, 0.50, 0.13], 0.012, of(Kind::Rubber, [26.0, 26.0, 26.0]));
    sketch.tube([0.11, 0.50, 0.13], [0.09, 0.28, 0.14], 0.012, of(Kind::Rubber, [26.0, 26.0, 26.0]));
    sketch.cube([-0.04, 0.36, 0.0], [0.04, 0.40, 0.05], metal(DARK));
    // The red sign over it.
    sketch.cube([-0.09, 0.82, 0.0], [0.09, 1.0, 0.008], plain([176.0, 38.0, 32.0]));
    sketch.cube([-0.03, 0.85, 0.008], [0.03, 0.94, 0.012], plain(WHITE));
}

/// A switch beside a door, and the cable in its duct up to the ceiling.
pub(super) fn switch(sketch: &mut Build, ceiling: f32) {
    sketch.cube([-0.045, 1.12, 0.0], [0.045, 1.24, 0.016], plain([212.0, 208.0, 194.0]));
    sketch.cube([-0.017, 1.15, 0.016], [0.017, 1.21, 0.028], plain([150.0, 146.0, 136.0]));
    // Fingers have left their mark about it.
    sketch.cube([-0.008, 1.24, 0.0], [0.008, ceiling, 0.012], plain([190.0, 186.0, 172.0]));
    sketch.cube([0.35, 0.28, 0.0], [0.44, 0.36, 0.016], plain([212.0, 208.0, 194.0]));
    for x in [0.375, 0.415] {
        sketch.ball([x, 0.32, 0.016], 0.008, plain(DARK));
    }
}

/// A waste bin with paper in and about it.
pub(super) fn bin(dice: &mut Rng, sketch: &mut Build) {
    let c = [[92.0, 96.0, 100.0], [60.0, 88.0, 70.0], [52.0, 52.0, 56.0]][dice.below(3) as usize];
    sketch.limb([0.17, 0.15, 0.17], [0.17, 0.25, 0.17], 0.13, 0.15, metal(c));
    sketch.drum([0.17, 0.0, 0.17], [0.17, 0.20, 0.17], 0.135, metal(c));
    sketch.drum([0.17, 0.36, 0.17], [0.17, 0.39, 0.17], 0.16, metal(times(c, 1.25)));
    sketch.drum([0.17, 0.22, 0.17], [0.17, 0.37, 0.17], 0.148, metal(c));
    sketch.drum([0.17, 0.39, 0.17], [0.17, 0.393, 0.17], 0.13, plain([24.0, 22.0, 20.0]));
    for _ in 0..2 + dice.below(4) {
        sketch.ball([dice.range_f32(0.08, 0.27), 0.39, dice.range_f32(0.08, 0.27)], dice.range_f32(0.03, 0.055), plain(PAPER));
    }
    for _ in 0..dice.below(3) {
        sketch.ball([dice.range_f32(0.34, 0.55), 0.035, dice.range_f32(0.08, 0.4)], 0.035, plain(PAPER));
    }
}

/// A chair that was knocked over, lying on its back.
pub(super) fn fallen_chair(dice: &mut Rng, sketch: &mut Build) {
    let wood = of(Kind::Timber, [[132.0, 92.0, 58.0], [98.0, 66.0, 44.0]][dice.below(2) as usize]);
    // The back on the floor, the seat upright, the legs level.
    for x in [-0.19, 0.19] {
        sketch.tube([x, 0.022, -0.45], [x, 0.022, 0.02], 0.022, wood);
        sketch.tube([x, 0.022, 0.02], [x, 0.43, 0.04], 0.022, wood);
        sketch.tube([x, 0.44, 0.04], [x, 0.46, 0.46], 0.020, wood);
        sketch.tube([x, 0.035, 0.04], [x, 0.06, 0.46], 0.020, wood);
    }
    sketch.cube([-0.21, 0.04, 0.02], [0.21, 0.46, 0.06], wood);
    sketch.cube([-0.17, 0.01, -0.44], [0.17, 0.035, -0.28], wood);
}

/// What lies on a floor: sheets of paper, a bottle, a flattened carton, plaster that fell. `x`, `z` from its place, within a metre.
pub(super) fn litter(dice: &mut Rng, sketch: &mut Build) {
    let turned = |a: f32| [[a.cos(), 0.0, a.sin()], [0.0, 1.0, 0.0], [-a.sin(), 0.0, a.cos()]];
    match dice.below(10) {
        // A heap of plaster and brick that came down.
        5 => {
            for k in 0..16 + dice.below(12) {
                let (a, far) = (dice.range_f32(0.0, 6.28), dice.range_f32(0.0, 0.42));
                let r = (0.085 - 0.13 * far).max(0.022) * dice.range_f32(0.6, 1.2);
                let c = if k % 4 == 0 { [150.0, 88.0, 66.0] } else { [178.0, 172.0, 158.0] };
                sketch.leaning([far * a.cos(), r * 0.6 + (0.42 - far) * 0.12, far * a.sin()], [r, r * 0.55, r * 0.8], turned(dice.range_f32(0.0, 6.28)), plain(times(c, dice.range_f32(0.75, 1.05))));
            }
        }
        // Planks that were torn up, across one another.
        6 => {
            for k in 0..2 + dice.below(3) {
                let at = [dice.range_f32(-0.2, 0.2), 0.016 + 0.03 * k as f32, dice.range_f32(-0.2, 0.2)];
                let wood = of(Kind::Timber, times([150.0, 116.0, 76.0], dice.range_f32(0.7, 1.1)));
                sketch.leaning(at, [dice.range_f32(0.4, 0.75), 0.015, 0.06], turned(dice.range_f32(0.0, 6.28)), wood);
            }
        }
        // Clothes that were pulled out and left.
        7 => {
            let c = [[92.0, 100.0, 80.0], [128.0, 60.0, 52.0], [80.0, 92.0, 120.0], [170.0, 160.0, 140.0]][dice.below(4) as usize];
            for _ in 0..4 {
                let (x, z) = (dice.range_f32(-0.25, 0.25), dice.range_f32(-0.18, 0.18));
                let cloth = of(Kind::Cloth, times(c, dice.range_f32(0.8, 1.15)));
                sketch.limb([x, 0.03, z], [x + dice.range_f32(-0.3, 0.3), 0.025, z + dice.range_f32(-0.3, 0.3)], dice.range_f32(0.04, 0.08), 0.03, cloth);
            }
        }
        // A bucket on its side.
        8 => {
            let c = [[118.0, 122.0, 124.0], [52.0, 84.0, 140.0], [150.0, 46.0, 40.0]][dice.below(3) as usize];
            sketch.limb([-0.16, 0.12, 0.0], [0.08, 0.14, 0.02], 0.10, 0.13, metal(c));
            sketch.drum([0.20, 0.14, 0.03], [0.215, 0.14, 0.031], 0.11, plain([30.0, 28.0, 26.0]));
            sketch.tube([0.0, 0.29, -0.06], [0.06, 0.29, 0.10], 0.006, metal(CHROME));
        }
        // Tins and bottles that were kicked over.
        9 => {
            for _ in 0..3 + dice.below(4) {
                let (x, z, a) = (dice.range_f32(-0.4, 0.4), dice.range_f32(-0.4, 0.4), dice.range_f32(0.0, 6.28));
                if dice.below(2) == 0 {
                    sketch.drum([x, 0.034, z], [x + 0.10 * a.cos(), 0.034, z + 0.10 * a.sin()], 0.034, metal([[170.0, 170.0, 164.0], [150.0, 60.0, 44.0], [60.0, 100.0, 70.0]][dice.below(3) as usize]));
                } else {
                    let glass = of(Kind::Glass, [[62.0, 96.0, 58.0], [110.0, 76.0, 40.0]][dice.below(2) as usize]);
                    sketch.drum([x, 0.0, z], [x, 0.19, z], 0.035, glass);
                    sketch.tube([x, 0.19, z], [x, 0.27, z], 0.013, glass);
                }
            }
        }
        0 | 1 => {
            for k in 0..2 + dice.below(5) {
                let at = [dice.range_f32(-0.5, 0.5), 0.004 + 0.002 * k as f32, dice.range_f32(-0.5, 0.5)];
                sketch.leaning(at, [0.105, 0.002, 0.148], turned(dice.range_f32(0.0, 6.28)), printed(times(PAPER, dice.range_f32(0.85, 1.05)), [70.0, 70.0, 80.0], dice.below(99)));
            }
        }
        2 => {
            let a = dice.range_f32(0.0, 6.28);
            let (s, c) = a.sin_cos();
            let glass = of(Kind::Glass, [[62.0, 96.0, 58.0], [110.0, 76.0, 40.0]][dice.below(2) as usize]);
            sketch.tube([0.0, 0.037, 0.0], [0.17 * s, 0.037, 0.17 * c], 0.037, glass);
            sketch.tube([0.17 * s, 0.037, 0.17 * c], [0.27 * s, 0.028, 0.27 * c], 0.014, glass);
        }
        3 => {
            sketch.leaning([0.0, 0.008, 0.0], [0.24, 0.006, 0.17], turned(dice.range_f32(0.0, 6.28)), of(Kind::Canvas, CARD));
            sketch.leaning([0.25, 0.012, 0.12], [0.11, 0.005, 0.15], turned(dice.range_f32(0.0, 6.28)), of(Kind::Canvas, times(CARD, 0.88)));
        }
        _ => {
            for _ in 0..6 + dice.below(8) {
                let r = dice.range_f32(0.012, 0.035);
                sketch.ball([dice.range_f32(-0.4, 0.4), r * 0.5, dice.range_f32(-0.15, 0.15)], r, plain(times([186.0, 180.0, 166.0], dice.range_f32(0.7, 1.05))));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashSet};

    use super::super::furniture::Stuff;
    use super::super::rooms::STOREY;
    use super::super::{Battle, BattleConfig};
    use super::Face;

    fn island(seed: u64, dark: f32) -> Battle {
        let mut b = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 1, whole: true, dark, ..BattleConfig::field() });
        (b.third, b.config.body_camera, b.goes_on) = (false, false, true);
        b.fighters[1].alive = false;
        // Nobody is on the way down: the eye is where he stands.
        b.air = None;
        b.loot.clear();
        b.lying.clear();
        b
    }

    /// Every sort of thing is somewhere on the island, and a round goes through what is thin of it.
    #[test]
    fn every_sort_of_thing_stands_in_some_house() {
        let mut all = HashSet::new();
        let mut cards = 0;
        for seed in [3, 5] {
            let b = island(seed, 0.0);
            for p in b.furniture().unwrap().values() {
                if let Stuff::Face(f) = p.stuff {
                    all.insert(format!("{f:?}"));
                }
                cards += usize::from(p.stuff == Stuff::Card);
            }
        }
        let want = [Face::Filing, Face::Doors, Face::Lockers, Face::Tools, Face::Desk, Face::Kitchen, Face::Cupboards, Face::Tiles, Face::Sink, Face::Stove, Face::Dispenser, Face::Post, Face::Enamel, Face::Pegboard, Face::Bench, Face::Keys, Face::Binders, Face::Canister, Face::Bowl, Face::Pallet];
        for f in want {
            assert!(all.contains(&format!("{f:?}")), "no {f:?} among {all:?}");
        }
        assert!(cards > 100);
    }

    /// The rooms are full along their walls, what is drawn alone stays in its house, and it is the same every time.
    #[test]
    fn the_walls_of_rooms_are_lined_and_what_is_drawn_stays_indoors() {
        let b = island(3, 0.0);
        let (pieces, props) = (b.furniture().unwrap(), b.props());
        let per_house = pieces.len() as f32 / b.houses.len() as f32;
        assert!(per_house > 60.0, "{per_house} boxes a house");
        for p in props {
            let h = &b.houses[p.house as usize];
            assert!((0..2).all(|k| p.lo[k] > h.lo[k] - 0.01 && p.hi[k] < h.hi[k] + 0.01), "{:?} {:?} out of {:?} {:?}: {} at {:?} {:?}", p.lo, p.hi, h.lo, h.hi, p.solids.len(), p.at, p.solids.iter().map(|s| s.paint.kind).collect::<Vec<_>>());
        }
        assert!(props.len() > b.houses.len() * 10, "{}", props.len());
        let again = island(3, 0.0);
        assert!(again.props().len() == props.len() && again.props().iter().zip(props).all(|(a, b)| a.at == b.at && a.solids.len() == b.solids.len()));
    }

    /// Nothing stands right before a window that one climbs through, and the ways from door to door and stairs are as wide as somebody with a gun.
    #[test]
    fn windows_and_ways_stay_clear() {
        let b = island(3, 0.0);
        let pieces = b.furniture().unwrap();
        let near = |p: [f32; 2], floor: f32, reach: f32| pieces.keys().any(|i| { let k = b.blocks[*i as usize]; k.y[1] > floor + 0.06 && k.y[0] < floor + 1.7 && (p[0] - p[0].clamp(k.lo[0], k.hi[0])).hypot(p[1] - p[1].clamp(k.lo[1], k.hi[1])) < reach });
        let (mut windows, mut ways) = (0, 0);
        for h in b.houses.iter() {
            for s in 0..h.storeys {
                let floor = h.floor + s as f32 * STOREY;
                for o in h.openings.iter().filter(|o| o.storey == s && o.window && !o.is_well(h.floor)) {
                    // Half a metre inwards of it, where one comes down.
                    let p = [o.at[0] - 0.5 * o.out.sin(), o.at[2] - 0.5 * o.out.cos()];
                    assert!(!near(p, floor, 0.12), "something stands before a window of {h:?}");
                    windows += 1;
                }
                let doors: Vec<[f32; 2]> = h.openings.iter().filter(|o| o.storey == s && !o.window).map(|o| [o.at[0], o.at[2]]).collect();
                for (a, b_) in doors.iter().flat_map(|a| doors.iter().map(move |b| (*a, *b))).filter(|(a, b)| a != b) {
                    for k in 2..=18 {
                        let t = k as f32 / 20.0;
                        assert!(!near([a[0] + (b_[0] - a[0]) * t, a[1] + (b_[1] - a[1]) * t], floor, 0.55), "a narrow way in {h:?}");
                    }
                    ways += 1;
                }
            }
        }
        assert!(windows > 100 && ways > 100, "{windows} {ways}");
    }

    /// With `detailed` off nothing is drawn of it that has no box, and the boxes are the same.
    #[test]
    fn without_detail_there_are_the_same_boxes_and_nothing_drawn_besides() {
        let of = |detailed: bool| Battle::new(5, BattleConfig { size_m: 800.0, bots: 1, detailed, ..BattleConfig::field() });
        let (a, b) = (of(true), of(false));
        assert!(b.props().is_empty() && !a.props().is_empty());
        assert!(a.blocks.len() == b.blocks.len() && a.blocks.iter().zip(b.blocks.iter()).all(|(a, b)| (a.lo, a.hi, a.y) == (b.lo, b.hi, b.y)));
    }

    /// The eye of a player and the camera from the air both see what is only drawn.
    #[test]
    fn what_is_drawn_alone_is_in_both_pictures() {
        let mut b = island(3, 0.0);
        let p = b.props().iter().find(|p| p.climbs).unwrap().clone();
        let (foot, head) = b.houses[p.house as usize].stairs.unwrap();
        let way = (head[0] - foot[0]).atan2(head[2] - foot[2]);
        for chest in [false, true] {
            b.config.body_camera = chest;
            b.stand(0, (foot[0] - 0.4 * way.sin(), foot[2] - 0.4 * way.cos()), 0);
            let f = &mut b.fighters[0];
            (f.y, f.yaw, f.pitch, f.armed) = (foot[1] + 0.01, way, 0.15, false);
            f.stays_put();
            let with = b.frame();
            let kept = b.props().to_vec();
            b.sets_props(Vec::new());
            let without = b.frame();
            b.sets_props(kept);
            let other = with.rgb.chunks(3).zip(without.rgb.chunks(3)).filter(|(a, b)| a != b).count();
            assert!(other > 1500, "chest {chest}: {other} points");
        }
    }

    fn save(folder: &std::path::Path, name: &str, b: &mut Battle) {
        let f = b.frame();
        std::fs::write(folder.join(format!("{name}.ppm")), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb.clone()].concat()).unwrap();
    }

    fn look(b: &mut Battle, at: [f32; 3], yaw: f32, pitch: f32) {
        b.stand(0, (at[0], at[2]), 0);
        let f = &mut b.fighters[0];
        (f.y, f.yaw, f.pitch, f.armed) = (at[1] + 0.01, yaw, pitch, false);
        f.stays_put();
    }

    /// For the eye: LOOK=FOLDER writes the stairs of some houses from below, from the side and from above, each sort of thing from near, and ten rooms
    /// from their doors, by day and at night with the lamps.
    #[test]
    fn things_to_look_at() {
        let Some(folder) = std::env::var_os("LOOK") else { return };
        let folder = std::path::PathBuf::from(folder);
        let chest = std::env::var_os("CHEST").is_some();
        let mut b = island(3, 0.0);
        b.config.body_camera = chest;
        // Stairs.
        let houses = b.houses.clone();
        for (n, (i, h)) in houses.iter().enumerate().filter(|(_, h)| h.stairs.is_some()).take(3).enumerate() {
            let (foot, head) = h.stairs.unwrap();
            let way = (head[0] - foot[0]).atan2(head[2] - foot[2]);
            let (s, c) = way.sin_cos();
            look(&mut b, [foot[0] - 0.9 * s, foot[1], foot[2] - 0.9 * c], way, 0.18);
            save(&folder, &format!("stair{n}_below"), &mut b);
            // From the middle of the room towards the middle of the flight.
            let mid = [(foot[0] + head[0]) / 2.0, foot[1], (foot[2] + head[2]) / 2.0];
            let middle = [(h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0];
            let aside = if s.abs() > c.abs() { [0.0, (middle[1] - mid[2]).signum()] } else { [(middle[0] - mid[0]).signum(), 0.0] };
            for far in [4.6, 3.8, 3.0, 5.4, 2.4, 6.2, 2.0, -3.8] {
                let from = [mid[0] + aside[0] * far - 1.2 * s, foot[1], mid[2] + aside[1] * far - 1.2 * c];
                if b.room_for([from[0], from[1] + 0.02, from[2]]) && !b.furniture().is_some_and(|p| p.keys().any(|i| { let k = b.blocks[*i as usize]; k.y[0] < from[1] + 1.8 && k.y[1] > from[1] + 0.3 && (from[0] - from[0].clamp(k.lo[0], k.hi[0])).hypot(from[2] - from[2].clamp(k.lo[1], k.hi[1])) < 0.6 })) && !b.blocked([from[0], from[1] + 1.6, from[2]], [mid[0], mid[1] + 1.9, mid[2]]) {
                    look(&mut b, from, (mid[0] - from[0]).atan2(mid[2] - from[2]), 0.0);
                    save(&folder, &format!("stair{n}_side"), &mut b);
                    break;
                }
            }
            look(&mut b, [head[0] - 0.15 * s, head[1], head[2] - 0.15 * c], way + std::f32::consts::PI + 0.15, -0.55);
            save(&folder, &format!("stair{n}_above"), &mut b);
            let _ = i;
        }
        // Each sort of thing: before its front. A new island: who was upstairs is not yet down.
        let mut b = island(3, 0.0);
        b.config.body_camera = chest;
        let mut seen: BTreeMap<String, u32> = BTreeMap::new();
        let mut all: Vec<(u32, super::super::furniture::Piece)> = b.furniture().unwrap().iter().map(|(i, p)| (*i, *p)).collect();
        all.sort_by_key(|a| a.0);
        for (i, p) in all {
            let name = match p.stuff { Stuff::Face(f) => format!("{f:?}"), Stuff::Books => "Books".into(), _ => continue };
            if ["Enamel", "Tiles", "Post", "Keys"].contains(&name.as_str()) || seen.get(&name).copied().unwrap_or(0) >= 1 {
                continue;
            }
            let k = b.blocks[i as usize];
            let h = &houses[p.house as usize];
            let floor = h.floor + ((k.y[0] - h.floor + 0.2) / STOREY).floor() * STOREY;
            let mid = [(k.lo[0] + k.hi[0]) / 2.0, (k.lo[1] + k.hi[1]) / 2.0];
            let way = match p.front { 0 => [-1.0, 0.0], 1 => [1.0, 0.0], 2 => [0.0, -1.0], _ => [0.0, 1.0] };
            for (far, aside) in [(2.0, 0.6), (2.0, -0.6), (1.6, 0.3), (1.7, -0.3), (2.6, 0.9)] {
                let from = [mid[0] + way[0] * far + way[1] * aside, floor, mid[1] + way[1] * far + way[0] * aside];
                if b.room_for([from[0], floor + 0.02, from[2]]) {
                    let yaw = (mid[0] - from[0]).atan2(mid[1] - from[2]);
                    look(&mut b, from, yaw, -0.36);
                    save(&folder, &format!("thing_{name}"), &mut b);
                    *seen.entry(name).or_default() += 1;
                    break;
                }
            }
        }
        // Ten rooms from their doors.
        for dark in [0.0, 0.85] {
            let mut b = island(3, dark);
            b.config.body_camera = chest;
            let mut n = 0;
            for h in b.houses.clone().iter() {
                for storey in 0..h.storeys.min(2) {
                    if n >= 10 || (storey == 1 && n % 2 == 0) {
                        continue;
                    }
                    let floor = h.floor + storey as f32 * STOREY;
                    let mid = [(h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0];
                    let from = match h.openings.iter().find(|o| !o.window && o.storey == storey) {
                        Some(d) => [d.at[0] - 0.7 * d.out.sin(), floor, d.at[2] - 0.7 * d.out.cos()],
                        None => h.flight(0).map(|f| f.1).unwrap_or([mid[0], floor, mid[1]]),
                    };
                    if !b.room_for([from[0], floor + 0.02, from[2]]) {
                        continue;
                    }
                    look(&mut b, from, (mid[0] - from[0]).atan2(mid[1] - from[2]), -0.2);
                    save(&folder, &format!("{}{n:02}", if dark == 0.0 { "day" } else { "lamps" }), &mut b);
                    n += 1;
                }
            }
        }
    }
}
