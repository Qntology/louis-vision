//! What lies about in a raid, each as large as it is (wares.rs has the list).

use sandbox_world::rng::hash2;

use super::super::wares::{of, Form, Sort};
use super::solid::{mul, paint, Heap, Kind, Paint, V};
use super::{dark as patch, Model};

const UPRIGHT: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn ware(n: u8, at: V, seed: u64, point: f32) -> Model {
    let w = of(n);
    let odd = hash2(seed ^ 0x7761_7265, (at[0] * 50.0) as i32, (at[2] * 50.0) as i32);
    let mut all = Heap { all: Vec::with_capacity(16), least: point * 0.3, ..Heap::default() };
    // As large as its cells: a hand's breadth and a half each.
    let (a, b) = (0.09 * f32::from(w.cells[0]) + 0.02, 0.09 * f32::from(w.cells[1]) + 0.02);
    let of_kind = |kind: Kind, c: V| Paint { seed: odd as u32, ..paint(kind, c) };
    let (metal, dull) = (of_kind(Kind::Metal, w.paint), of_kind(Kind::Rubber, w.paint));
    let (black, pale) = (of_kind(Kind::Rubber, mul(w.paint, 0.45)), paint(Kind::Plain, [224.0, 216.0, 188.0]));
    match w.form {
        Form::Box => {
            all.cube([0.0, 0.07, 0.0], [a, 0.07, b], UPRIGHT, dull);
            all.cube([0.0, 0.08, 0.0], [a + 0.002, 0.024, b + 0.002], UPRIGHT, pale);
        }
        Form::Case => {
            all.cube([0.0, 0.075, 0.0], [a, 0.075, b], UPRIGHT, dull);
            all.cube([0.0, 0.1, 0.0], [a + 0.003, 0.006, b + 0.003], UPRIGHT, black);
            all.cube([0.0, 0.16, 0.0], [0.05, 0.012, 0.015], UPRIGHT, black);
            if matches!(w.sort, Sort::Medical { .. } | Sort::Cure(_)) {
                let red = paint(Kind::Plain, [204.0, 38.0, 36.0]);
                all.cube([0.0, 0.151, 0.0], [0.055, 0.002, 0.016], UPRIGHT, red);
                all.cube([0.0, 0.151, 0.0], [0.016, 0.002, 0.055], UPRIGHT, red);
            }
        }
        Form::Roll => {
            all.drum([0.0, 0.0, 0.0], [0.0, 0.09, 0.0], b * 0.95, metal);
            all.drum([0.0, 0.089, 0.0], [0.0, 0.094, 0.0], b * 0.4, black);
            if w.cells[0] > w.cells[1] {
                all.drum([a * 0.9, 0.0, 0.0], [a * 0.9, 0.07, 0.0], b * 0.8, metal);
            }
        }
        Form::Tin => {
            all.drum([0.0, 0.0, 0.0], [0.0, 0.15, 0.0], b * 0.8, metal);
            all.drum([0.0, 0.05, 0.0], [0.0, 0.11, 0.0], b * 0.81, pale);
        }
        Form::Board => {
            all.cube([0.0, 0.02, 0.0], [a, 0.02, b * 1.2], UPRIGHT, dull);
            all.cube([0.03, 0.045, 0.02], [0.03, 0.008, 0.03], UPRIGHT, black);
        }
        Form::Key => {
            // On a tag of its colour, larger than life or nobody would find it.
            all.cube([0.0, 0.012, 0.0], [0.07, 0.012, 0.045], UPRIGHT, dull);
            all.drum([0.1, 0.0, 0.0], [0.1, 0.02, 0.0], 0.035, of_kind(Kind::Metal, [206.0, 206.0, 200.0]));
            all.cube([0.19, 0.01, 0.0], [0.07, 0.01, 0.012], UPRIGHT, of_kind(Kind::Metal, [206.0, 206.0, 200.0]));
        }
        Form::Heap => {
            all.cube([0.0, 0.09, 0.0], [a * 0.8, 0.09, b * 0.7], UPRIGHT, metal);
            all.drum([-a, 0.11, 0.0], [a, 0.11, 0.0], b * 0.45, metal);
            all.drum([a * 0.3, 0.1, -b * 0.9], [a * 0.3, 0.1, b * 0.9], 0.035, black);
        }
    }
    let mut m = Model::new(at, (odd % 628) as f32 * 0.01, all.all);
    m.dark = vec![patch([-a * 0.6, 0.0], [a * 0.6, 0.0], b * 0.9, 0.09, 0.5)];
    m
}
