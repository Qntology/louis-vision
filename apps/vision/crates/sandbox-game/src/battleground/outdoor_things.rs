//! What stands out of doors on the maps of the raids, and in their halls, and is more than boxes: lamp posts, pylons with their wires, pipes on supports, fences with
//! wire on top, cars, lorries, containers, barrels. Each has a hull of boxes among the blocks, which stops feet, looks and rounds, and true solids about it that are
//! only drawn (props.rs). The hull lies a finger within the solids, so that it is never seen where they are near enough to be drawn; far off it stands for them.
//!
//! A thing says where it is and which way its own x and z go over the land: turned or mirrored maps need nothing else.

use super::figure::solid::{Kind, V};
use super::land::Land;
use super::props::{metal, of, plain, Build, Prop};
use super::world::{Block, Solid};

type C = [f32; 3];

/// The house of a thing that belongs to none.
pub const NOWHERE: u32 = u32::MAX;

/// What there is. Sizes in metres, in the measure of the thing: x along it, z across, both from its middle, y up from its foot.
#[derive(Clone, Debug)]
pub enum Out {
    /// A street lamp on a bent pole.
    Lamp { high: f32 },
    /// A wire that hangs between two places; each is from the foot of the thing.
    Wire { from: V, to: V, sags: f32 },
    /// A drum for oil.
    Barrel { c: C },
    /// A thing of the station under the ground (station_things.rs).
    Station(super::station_things::Station),
}

#[derive(Clone, Debug)]
pub struct Standing {
    pub what: Out,
    pub at: [f32; 2],
    /// How high its foot is; none: on the land, as high as that is there.
    pub y: Option<f32>,
    /// Which way its own x and z go: one long, along the land.
    pub x: [f32; 2],
    pub z: [f32; 2],
}

/// A box of a hull: from, to, paint.
type Hull = (V, V, C);

impl Out {
    /// So that it stands at a place, turned by quarters: 0 with its x along x.
    pub fn stands(self, at: [f32; 2], y: Option<f32>, quarter: u32) -> Standing {
        let (x, z) = [([1.0, 0.0], [0.0, 1.0]), ([0.0, 1.0], [-1.0, 0.0]), ([-1.0, 0.0], [0.0, -1.0]), ([0.0, -1.0], [1.0, 0.0])][quarter as usize % 4];
        Standing { what: self, at, y, x, z }
    }

    /// Turned by an angle: only for what has no hull, or one that is as wide as long.
    pub fn leans(self, at: [f32; 2], y: Option<f32>, angle: f32) -> Standing {
        let (s, c) = angle.sin_cos();
        Standing { what: self, at, y, x: [c, s], z: [-s, c] }
    }

    /// From how far it is drawn as it is.
    fn reach(&self) -> f32 {
        match self {
            Out::Lamp { .. } => 90.0,
            Out::Wire { .. } => 110.0,
            Out::Barrel { .. } => 45.0,
            Out::Station(s) => s.reach(),
        }
    }

    fn hull(&self) -> Vec<Hull> {
        match self {
            Out::Lamp { high } => vec![([-0.07, 0.0, -0.07], [0.07, high * 0.9, 0.07], [92.0, 92.0, 90.0])],
            Out::Wire { .. } => Vec::new(),
            Out::Barrel { c } => vec![([-0.2, 0.0, -0.2], [0.2, 0.86, 0.2], c.map(|v| v * 0.8))],
            Out::Station(s) => s.hull(),
        }
    }

    fn sketch(&self, b: &mut Build) {
        match self {
            Out::Lamp { high } => {
                let grey = metal([128.0, 128.0, 124.0]);
                b.limb([0.0, 0.0, 0.0], [0.0, high * 0.9, 0.0], 0.095, 0.055, grey);
                b.cube([-0.14, 0.0, -0.14], [0.14, 0.5, 0.14], grey);
                // The arm bends over the road.
                let bow: Vec<V> = (0..=5).map(|k| { let t = k as f32 / 5.0; [1.5 * t, high * 0.9 + high * 0.1 * (t * std::f32::consts::FRAC_PI_2).sin(), 0.0] }).collect();
                bow.windows(2).for_each(|w| b.tube(w[0], w[1], 0.04, grey));
                b.cube([1.35, high - 0.07, -0.13], [2.05, high + 0.06, 0.13], metal([150.0, 150.0, 146.0]));
                b.cube([1.5, high - 0.1, -0.1], [1.98, high - 0.06, 0.1], of(Kind::Glass, [214.0, 208.0, 190.0]));
            }
            Out::Wire { from, to, sags } => {
                let at = |t: f32| -> V { std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t - if k == 1 { 4.0 * sags * t * (1.0 - t) } else { 0.0 }) };
                (0..14).for_each(|k| b.tube(at(k as f32 / 14.0), at((k + 1) as f32 / 14.0), 0.022, plain([34.0, 33.0, 32.0])));
            }
            Out::Barrel { c } => {
                b.drum([0.0, 0.0, 0.0], [0.0, 0.88, 0.0], 0.292, metal(*c));
                for y in [0.02, 0.3, 0.59, 0.86] {
                    b.drum([0.0, y - 0.014, 0.0], [0.0, y + 0.014, 0.0], 0.303, metal(c.map(|v| v * 0.86)));
                }
                b.drum([0.14, 0.88, 0.0], [0.14, 0.9, 0.0], 0.035, metal([150.0, 146.0, 138.0]));
            }
            Out::Station(s) => s.sketch(b),
        }
    }
}

impl Standing {
    fn foot(&self, land: &Land) -> V {
        [self.at[0], self.y.unwrap_or_else(|| land.height(self.at[0], self.at[1]) - 0.02), self.at[1]]
    }

    /// Its boxes where it stands, with their paint.
    pub(super) fn hull(&self, land: &Land) -> Vec<(Block, C)> {
        let foot = self.foot(land);
        let over = |p: V| [0, 1].map(|k| self.at[k] + self.x[k] * p[0] + self.z[k] * p[2]);
        self.what.hull().into_iter().map(|(a, b, c)| {
            let (p, q) = (over(a), over(b));
            (Block { lo: [p[0].min(q[0]), p[1].min(q[1])], hi: [p[0].max(q[0]), p[1].max(q[1])], y: [foot[1] + a[1], foot[1] + b[1]], solid: Solid::Wall }, c)
        }).collect()
    }

    pub(super) fn drawn(&self, land: &Land) -> Option<Prop> {
        // A railing is laid as those of the stairs of houses are (railings.rs).
        if let Out::Station(super::station_things::Station::Rail { long, rise }) = self.what {
            let from = self.foot(land);
            let to = [from[0] + self.x[0] * long, from[1] + rise, from[2] + self.x[1] * long];
            // A flight's line goes through the front edges of its steps.
            let run = if rise == 0.0 {
                super::railings::Run::level(from, to)
            } else {
                let high = super::rooms::STOREY / super::rooms::STEPS as f32;
                super::railings::Run { from: [from[0], from[1] + high, from[2]], to, wall: None, steps: Some((super::rooms::TREAD, high)), beyond: [0.25; 2] }
            };
            return super::railings::along(&[run], NOWHERE, 0, false, [104.0, 110.0, 114.0]).pop().map(|p| Prop { reach: self.what.reach(), ..p });
        }
        let mut b = Build::new();
        self.what.sketch(&mut b);
        let level = |w: [f32; 2]| [w[0], 0.0, w[1]];
        (!b.is_empty()).then(|| b.stands(self.foot(land), level(self.x), level(self.z), None, NOWHERE, 0, self.what.reach()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_of_each() -> Vec<Out> {
        vec![Out::Lamp { high: 7.0 }, Out::Wire { from: [0.0, 6.0, 0.0], to: [30.0, 6.0, 4.0], sags: 0.8 }, Out::Barrel { c: [60.0, 84.0, 110.0] }]
    }

    #[test]
    fn a_hull_lies_within_what_is_drawn_about_it_whichever_way_it_stands() {
        let land = Land::flat(96.0);
        for what in one_of_each() {
            for quarter in 0..4 {
                let s = what.clone().stands([40.0, 50.0], None, quarter);
                let p = s.drawn(&land).unwrap();
                for (b, _) in s.hull(&land) {
                    assert!((0..2).all(|k| b.lo[k] > p.lo[k] - 0.01 && b.hi[k] < p.hi[k] + 0.01), "{what:?} turned {quarter}: {b:?} {:?} {:?}", p.lo, p.hi);
                }
            }
        }
    }
}
