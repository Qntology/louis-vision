//! What is fixed to a rifle, as true solids on it: on the ground, in the hands and on the back.

use super::super::kit::{Parts, Piece, DOT, GRIP, HOLO, LAMP, MAGAZINE, MUZZLE, RAIL, SIGHT, SIX, THREE, TWO};
use super::solid::{add, frame, mul, paint, Heap, Kind, V};

/// `grip`, `dir` and `up` as for [`super::people::rifle`], which has drawn the gun and the tube of any scope.
pub fn fit(all: &mut Heap, grip: V, dir: V, up: V, gun: u8, parts: Parts, lamp_on: bool) {
    if parts == Parts::default() {
        return;
    }
    let axes = frame(dir, up);
    let at = |x: f32, y: f32, z: f32| add(add(add(grip, mul(axes[0], x)), mul(axes[1], y)), mul(axes[2], z));
    let (black, grey) = (paint(Kind::Metal, [30.0, 31.0, 33.0]), paint(Kind::Metal, [74.0, 76.0, 80.0]));
    let g = gun as usize % 4;
    let (hand, end) = ([0.38, 0.36, 0.26, 0.44][g], super::people::MUZZLE[g]);
    let small = std::mem::replace(&mut all.fine, true);
    let cube = |all: &mut Heap, x: f32, y: f32, z: f32, half: V, c| all.cube(at(x, y, z), half, axes, c);
    match parts.0[MUZZLE] {
        1 => {
            all.drum(at(0.0, 0.006, end - 0.035), at(0.0, 0.006, end + 0.045), 0.0205, grey);
            for z in [0.0, 0.024] {
                cube(all, 0.0, 0.012, end + z, [0.0212, 0.018, 0.005], black);
            }
        }
        2 => {
            for (x, y) in [(0.011, 0.0), (-0.011, 0.0), (0.0, 0.011), (0.0, -0.011)] {
                all.limb(at(x * 0.6, 0.006 + y * 0.6, end - 0.02), at(x * 1.3, 0.006 + y * 1.3, end + 0.05), 0.006, 0.005, grey);
            }
        }
        3 => {
            all.fine = false;
            all.drum(at(0.0, 0.006, end - 0.05), at(0.0, 0.006, end + 0.15), 0.0245, black);
            all.fine = true;
        }
        _ => {}
    }
    let fore = hand - 0.075;
    match parts.0[GRIP] {
        1 => all.limb(at(0.0, -0.03, fore), at(0.0, -0.125, fore - 0.006), 0.0165, 0.0155, black),
        2 => {
            all.flat_limb(at(0.0, -0.026, fore + 0.06), at(0.0, -0.075, fore - 0.045), 0.016, 0.017, axes[0], 0.8, black);
            all.limb(at(0.0, -0.075, fore - 0.045), at(0.0, -0.03, fore - 0.07), 0.012, 0.011, black);
        }
        3 => all.limb(at(0.0, -0.028, fore), at(0.0, -0.07, fore), 0.013, 0.02, grey),
        _ => {}
    }
    // Where the magazine of each gun ends, and which way it goes on.
    let (foot, on, wide) = [([0.0, -0.165, 0.115], [0.0, -0.075, 0.018], 0.0285), ([0.0, -0.185, 0.155], [0.0, -0.065, 0.045], 0.0285), ([0.0, -0.2, 0.125], [0.0, -0.075, 0.003], 0.0235), ([0.0, -0.1, 0.095], [0.0, -0.07, 0.006], 0.0335)][g];
    match parts.0[MAGAZINE] {
        1 => {
            all.fine = false;
            all.flat_limb(at(foot[0], foot[1], foot[2]), at(foot[0], foot[1] + on[1], foot[2] + on[2]), wide, wide, axes[2], 0.42, grey);
            all.fine = true;
        }
        2 => {
            // A loop to pull it out by.
            let red = paint(Kind::Rubber, [168.0, 74.0, 46.0]);
            cube(all, 0.0, foot[1] - 0.012, foot[2], [0.015, 0.016, wide + 0.004], red);
        }
        _ => {}
    }
    let glass = paint(Kind::Glass, [70.0, 84.0, 130.0]);
    match parts.0[SIGHT] {
        DOT => {
            cube(all, 0.0, 0.044, 0.05, [0.013, 0.012, 0.026], black);
            all.drum(at(0.0, 0.074, 0.02), at(0.0, 0.074, 0.08), 0.0225, black);
            all.drum(at(0.0, 0.074, 0.0185), at(0.0, 0.074, 0.0815), 0.0165, paint(Kind::Glass, [150.0, 66.0, 60.0]));
        }
        HOLO => {
            cube(all, 0.0, 0.046, 0.045, [0.02, 0.014, 0.05], black);
            for x in [-0.025, 0.025] {
                cube(all, x, 0.078, 0.06, [0.004, 0.024, 0.022], black);
            }
            cube(all, 0.0, 0.104, 0.06, [0.029, 0.004, 0.022], black);
            cube(all, 0.0, 0.08, 0.06, [0.022, 0.02, 0.002], glass);
        }
        TWO => cube(all, 0.0, 0.07, 0.03, [0.021, 0.018, 0.035], black),
        THREE => cube(all, 0.0, 0.078, 0.05, [0.017, 0.022, 0.06], black),
        SIX => {
            all.drum(at(0.0, 0.07, 0.12), at(0.0, 0.07, 0.21), 0.029, black);
            all.drum(at(0.0, 0.07, 0.209), at(0.0, 0.07, 0.2125), 0.024, glass);
            all.drum(at(0.0, 0.07, -0.1), at(0.0, 0.07, -0.03), 0.023, black);
            all.drum(at(-0.03, 0.07, 0.03), at(0.03, 0.095, 0.03), 0.011, black);
        }
        _ => {}
    }
    match parts.0[RAIL] {
        0 => {}
        LAMP => {
            all.drum(at(0.034, 0.004, hand - 0.12), at(0.034, 0.004, hand - 0.03), 0.0135, black);
            all.drum(at(0.034, 0.004, hand - 0.035), at(0.034, 0.004, hand + 0.012), 0.0185, black);
            let lens = if lamp_on { paint(Kind::Lamp, [255.0, 252.0, 236.0]) } else { paint(Kind::Glass, [150.0, 158.0, 168.0]) };
            all.drum(at(0.034, 0.004, hand + 0.0115), at(0.034, 0.004, hand + 0.0145), 0.0155, lens);
        }
        _ => {
            cube(all, 0.032, 0.006, hand - 0.07, [0.012, 0.013, 0.036], black);
            all.drum(at(0.032, 0.006, hand - 0.035), at(0.032, 0.006, hand - 0.032), 0.006, paint(Kind::Lamp, [220.0, 40.0, 30.0]));
        }
    }
    all.fine = small;
}

/// The gun he carries on his back, across it.
pub fn on_the_back(all: &mut Heap, hips: V, neck: V, p: &Piece, odd: u64) {
    let up = super::solid::unit(super::solid::sub(neck, hips));
    let mid = add(super::solid::lerp(hips, neck, 0.62), [0.0, 0.0, -0.2]);
    let dir = super::solid::unit(add(up, [0.55, 0.0, 0.0]));
    let from = add(mid, mul(dir, -0.12));
    super::people::rifle(all, from, dir, [0.0, 0.0, -1.0], p.gun, p.parts.times() > 1.0, odd);
    fit(all, from, dir, [0.0, 0.0, -1.0], p.gun, p.parts, false);
}

#[cfg(test)]
mod tests {
    use super::super::super::kit::KINDS;
    use super::*;

    #[test]
    fn every_part_adds_something_to_every_gun_and_stays_near_it() {
        for gun in 0..4u8 {
            for (slot, kinds) in KINDS.iter().enumerate() {
                for kind in 1..=*kinds {
                    let mut all = Heap::default();
                    fit(&mut all, [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], gun, Parts::default().with(slot, kind), false);
                    let own = slot == SIGHT && kind == super::super::super::kit::FOUR;
                    assert!(own || !all.all.is_empty(), "slot {slot} kind {kind}: only the tube of the four power scope is drawn with the gun");
                    assert!(all.all.iter().flat_map(|s| s.ends).all(|(p, _)| p[0].abs() < 0.06 && (-0.3..0.13).contains(&p[1]) && (-0.15..0.9).contains(&p[2])));
                }
            }
        }
    }
}
