//! Steel railings: a round handrail that follows the slope, thinner rails below it, posts on foot plates with their bolts. Along the open side of every flight
//! of stairs, round the hole in the floor above, and a handrail on brackets on the wall side. Sight and rounds go between the bars, and no foot is held: a
//! slope cannot be said with upright boxes, and a box that held feet would hide as well. A caller with other walks in the air, as a works has them, gives
//! its own straight runs.

use sandbox_world::rng::hash2;

use super::figure::solid::{Kind, V};
use super::props::{metal, of, Build, Prop};
use super::rooms::{House, STAIR_WIDE, STEPS, STOREY, TREAD};

/// The top of the handrail so high over what one walks on.
pub const HIGH_M: f32 = 0.95;
/// The handrail goes on so far level beyond the first and the last step.
const LEVEL_M: f32 = 0.28;
const HAND_R: f32 = 0.024;
const RAIL_R: f32 = 0.013;
/// A post at least every so many metres.
const POSTS_M: f32 = 1.3;
/// The thinner rails so far under the top of the handrail.
const RAILS: [f32; 3] = [0.26, 0.48, 0.70];

/// A straight run of railing: the two ends of the line it follows, at the height of what one walks on there, and how it is held.
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub from: V,
    pub to: V,
    /// A handrail alone on brackets from a wall that lies this way (one long, level): no posts, no lower rails.
    pub wall: Option<V>,
    /// It goes up in steps of this depth and height along its way, each post standing on its step.
    pub steps: Option<(f32, f32)>,
    /// So far the handrail goes on level before its first end and after its last.
    pub beyond: [f32; 2],
}

impl Run {
    pub fn level(from: V, to: V) -> Self {
        Run { from, to, wall: None, steps: None, beyond: [0.0; 2] }
    }

    fn long(&self) -> f32 {
        (self.to[0] - self.from[0]).hypot(self.to[2] - self.from[2])
    }

    /// The place of the line so far along it over the ground.
    fn point(&self, u: f32) -> V {
        let t = u / self.long().max(1e-3);
        std::array::from_fn(|k| self.from[k] + (self.to[k] - self.from[k]) * t)
    }

    /// What a post that stands so far along stands on.
    fn foot(&self, u: f32) -> f32 {
        match self.steps {
            // The nosing line goes through the front edge of every step: between two of them the step is flat and under the line.
            Some((deep, high)) => self.from[1] + ((u / deep).floor() * high).min(self.to[1] - self.from[1]),
            None => self.point(u)[1],
        }
    }

    /// Where its posts stand, along it.
    pub fn posts(&self) -> Vec<f32> {
        if self.wall.is_some() {
            return Vec::new();
        }
        let long = self.long();
        let (first, last) = (0.07f32.min(long / 2.0), long - 0.07f32.min(long / 2.0));
        let n = ((last - first) / POSTS_M).ceil().max(1.0) as usize;
        (0..=n).map(|k| first + (last - first) * k as f32 / n as f32).collect()
    }
}

/// The colour of the enamel on the railings of one house.
fn enamel(house: u32) -> V {
    [[52.0, 76.0, 58.0], [104.0, 110.0, 114.0], [44.0, 45.0, 48.0], [86.0, 48.0, 40.0]][(hash2(0x7261_696c, house as i32, 3) % 4) as usize]
}

const BARE: V = [158.0, 156.0, 148.0];
const RUSTY: V = [128.0, 72.0, 42.0];

/// Draws one run into a thing that is made in the ways of the world.
fn lay(b: &mut Build, origin: V, run: &Run, c: V) {
    let rel = |p: V| [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
    let up = |p: V, h: f32| rel([p[0], p[1] + h, p[2]]);
    let long = run.long();
    if long < 0.05 {
        return;
    }
    let way = [(run.to[0] - run.from[0]) / long, (run.to[2] - run.from[2]) / long];
    let level = |p: V, by: f32| [p[0] + way[0] * by, p[1], p[2] + way[1] * by];
    let paint = metal(c);
    let top = HIGH_M - HAND_R;
    // The handrail, and its level ends, closed with a knob.
    let ends = [level(run.from, -run.beyond[0]), level(run.to, run.beyond[1])];
    b.tube(up(run.from, top), up(run.to, top), HAND_R, paint);
    // Bare steel where hands have rubbed the paint off its top.
    b.tube(up(run.from, top + HAND_R * 0.72), up(run.to, top + HAND_R * 0.72), HAND_R * 0.45, metal(BARE));
    for (end, beyond, p) in [(run.from, run.beyond[0], ends[0]), (run.to, run.beyond[1], ends[1])] {
        if beyond > 0.0 {
            b.tube(up(end, top), up(p, top), HAND_R, paint);
        }
        b.ball(up(p, top), HAND_R * 1.15, paint);
    }
    if let Some(wall) = run.wall {
        let n = (long / 1.2).ceil().max(1.0) as usize;
        for k in 0..=n {
            let p = run.point(0.1 + (long - 0.2) * k as f32 / n as f32);
            let on_wall = [p[0] + wall[0] * 0.062, p[1], p[2] + wall[2] * 0.062];
            b.tube(up(p, top - 0.03), up(on_wall, top - 0.09), 0.008, paint);
            b.drum(up(on_wall, top - 0.09), up([on_wall[0] + wall[0] * 0.012, on_wall[1], on_wall[2] + wall[2] * 0.012], top - 0.09), 0.032, paint);
        }
        return;
    }
    for under in RAILS {
        b.tube(up(run.from, top - under), up(run.to, top - under), RAIL_R, paint);
    }
    for u in run.posts() {
        let p = run.point(u);
        let foot = run.foot(u);
        let base = [p[0], foot, p[2]];
        b.tube(rel(base), up(p, top - 0.01), HAND_R * 0.92, paint);
        // A plate of a hand's breadth with four bolts, and rust where it meets the post.
        let r = rel(base);
        b.cube([r[0] - 0.05, r[1], r[2] - 0.05], [r[0] + 0.05, r[1] + 0.012, r[2] + 0.05], of(Kind::Metal, [(c[0] + RUSTY[0]) / 2.0, (c[1] + RUSTY[1]) / 2.0, (c[2] + RUSTY[2]) / 2.0]));
        for (sx, sz) in [(-0.034, -0.034), (0.034, -0.034), (-0.034, 0.034), (0.034, 0.034)] {
            b.ball([r[0] + sx, r[1] + 0.014, r[2] + sz], 0.008, metal(BARE));
        }
        b.tube([r[0], r[1] + 0.008, r[2]], [r[0], r[1] + 0.045, r[2]], HAND_R * 1.06, metal(RUSTY));
    }
}

/// The railings along some runs, as things to draw: one for each run.
pub fn along(runs: &[Run], house: u32, storey: u32, climbs: bool, colour: V) -> Vec<Prop> {
    runs.iter().filter_map(|run| {
        let origin = [(run.from[0] + run.to[0]) / 2.0, run.from[1].min(run.to[1]), (run.from[2] + run.to[2]) / 2.0];
        let mut b = Build::new();
        lay(&mut b, origin, run, colour);
        (!b.is_empty()).then(|| Prop { climbs, ..b.done(origin, house, storey, 45.0) })
    }).collect()
}

/// The runs of one flight of a house: up its open side, along its wall, and round the hole that it leaves in the floor above.
fn of_a_flight(home: &House, (foot, head): (V, V)) -> [Vec<Run>; 2] {
    // The way of the flight and across it, and where its first step begins.
    let k = if (head[0] - foot[0]).abs() > (head[2] - foot[2]).abs() { 0 } else { 2 };
    let (along, across) = (k, 2 - k);
    let dir = (head[along] - foot[along]).signum();
    let low = foot[along] + dir * 0.6;
    let across_side = across / 2;
    let middle = (home.lo[across_side] + home.hi[across_side]) / 2.0;
    // 1 towards the wall of the flight.
    let wall = (foot[across] - middle).signum();
    let rise = STOREY / STEPS as f32;
    let run = STEPS as f32 * TREAD;
    let place = |u: f32, off: f32, y: f32| {
        let mut p = [0.0, y, 0.0];
        p[along] = low + dir * u;
        p[across] = foot[across] + wall * off;
        p
    };
    // The line through the front edges of the steps: a step high at the first, level with the floor above at the last.
    let (bottom, top) = ((0.0, foot[1] + rise), ((STEPS - 1) as f32 * TREAD, foot[1] + STOREY));
    let open = -(STAIR_WIDE / 2.0 - 0.07);
    let mut flight = vec![Run { from: place(bottom.0, open, bottom.1), to: place(top.0, open, top.1), wall: None, steps: Some((TREAD, rise)), beyond: [LEVEL_M, LEVEL_M] }];
    let mut towards_wall = [0.0; 3];
    towards_wall[across] = wall;
    let off = STAIR_WIDE / 2.0 - 0.075;
    flight.push(Run { from: place(bottom.0, off, bottom.1), to: place(top.0, off, top.1), wall: Some(towards_wall), steps: None, beyond: [LEVEL_M, LEVEL_M] });
    // On the floor above: along the open side of the hole as far as the last step, and across its lower end, where nothing is to walk on.
    let y = foot[1] + STOREY;
    let edge = -(STAIR_WIDE / 2.0 + 0.05);
    let above = vec![Run::level(place(-0.05, edge, y), place(run - TREAD, edge, y)), Run::level(place(-0.05, STAIR_WIDE / 2.0 - 0.08, y), place(-0.05, edge, y))];
    [flight, above]
}

/// The railings of a house with more than one storey.
pub fn of_a_house(home: &House, number: u32) -> Vec<Prop> {
    let c = enamel(number);
    (0..2u32).filter_map(|from| home.flight(from).map(|f| (from, f))).flat_map(|(from, f)| {
        let [flight, above] = of_a_flight(home, f);
        let mut all = along(&flight, number, from, true, c);
        all.extend(along(&above, number, from + 1, false, c));
        all
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig};
    use super::*;

    /// Posts stand on their steps, under the handrail, and no farther apart than a person would trust.
    #[test]
    fn the_posts_of_a_flight_stand_on_its_steps_under_the_handrail() {
        let b = Battle::new(3, BattleConfig { size_m: 800.0, bots: 1, ..BattleConfig::field() });
        let mut flights = 0;
        for h in b.houses.iter() {
            let Some((foot, head)) = h.stairs else { continue };
            flights += 1;
            let [up, above] = of_a_flight(h, (foot, head));
            let open = up[0];
            let posts = open.posts();
            assert!(posts.len() >= 3 && posts.windows(2).all(|w| w[1] - w[0] <= POSTS_M + 1e-3), "{posts:?}");
            for u in posts {
                let (p, stands) = (open.point(u), open.foot(u));
                // The ground under the middle of the post is the step it stands on.
                let floor = b.blocks.iter().filter(|k| k.solid == super::super::world::Solid::Floor && k.lo[0] <= p[0] && k.hi[0] >= p[0] && k.lo[1] <= p[2] && k.hi[1] >= p[2] && k.y[1] < stands + 0.2).map(|k| k.y[1]).fold(f32::MIN, f32::max);
                assert!((floor - stands).abs() < 0.02, "a post at {u} stands on {stands} and the step is at {floor}");
                assert!(p[1] + HIGH_M - stands > 0.9 && p[1] + HIGH_M - stands < 1.2);
            }
            assert!(up[1].wall.is_some() && above.len() == 2);
        }
        assert!(flights > 20);
    }

    /// Where the rules ask for it every flight has its railings, and what is drawn of them is there for the eye alone.
    #[test]
    fn every_flight_has_railings_that_stop_nothing() {
        let of = |detailed: bool| Battle::new(3, BattleConfig { size_m: 800.0, bots: 1, detailed, ..BattleConfig::field() });
        let (with, without) = (of(true), of(false));
        assert_eq!(with.blocks.len(), without.blocks.len());
        let props = with.props();
        for (n, h) in with.houses.iter().enumerate().filter(|(_, h)| h.stairs.is_some()) {
            let flight = props.iter().find(|p| p.house == n as u32 && p.climbs).expect("a railing");
            let foot = h.stairs.unwrap().0;
            assert!((flight.at[1] - foot[1]).abs() < 0.5);
            // Within the house.
            assert!((0..2).all(|k| flight.lo[k] > h.lo[k] && flight.hi[k] < h.hi[k]), "{:?} {:?} in {:?} {:?}", flight.lo, flight.hi, h.lo, h.hi);
        }
        assert!(without.props().is_empty());
    }
}
