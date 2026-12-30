//! From the plane to a house with its eyes open, by the rules of the closer look. It opens the map, reads where it is, where the next zone and the
//! houses are, and shuts it again. Between two such glances it goes by its compass and by how fast one flies, which are rules of the game, and holds
//! the key for free look to see what is below, beside and behind it. Where it sees somebody beside the house it wants, it takes another one.

use super::like::{CHUTE_GLIDES, DOOR_STEPS, GLIDES, OPENS_AT};
use super::player::{turn, Signs};
use super::senses::{Look, SightKind};
use super::survivor::{apart, press, Survivor};
use super::world::turn_between;
use super::{Repeat, StepInput, MAX_DX, MAX_DY, RAD_PER_COUNT, STEPS_PER_S};
use crate::render::GameFrame;

/// What it knows on its way down. Places are in cells of the map.
#[derive(Clone, Debug, Default)]
pub(super) struct Descent {
    /// Where it takes itself to be, when that was, and which way its body looks.
    at: Option<(f32, f32)>,
    now: u64,
    way: Option<f32>,
    /// Whether its way comes from a compass it has read. Before a pale sky most compasses of a streamed picture are not read, and till the first one is,
    /// its way is a guess that no reading has to overrule.
    known: bool,
    /// What the compass said last that it did not believe: how far beside its own way, and how many readings said the same since.
    odd: (f32, u32),
    /// For how many steps its last act went along.
    along: u32,
    /// The plane over the map, cells a step.
    plane: Option<(f32, f32)>,
    /// When it read the map last and where it was then, and when it means to read it again.
    read: Option<(u64, (f32, f32))>,
    again: u64,
    /// Where the last picture looked beside its body: to the right and up. And which way is next.
    aside: (f32, f32),
    turns: usize,
    /// People it saw below, and when.
    people: Vec<((f32, f32), u64)>,
    /// How often it took another house because of them.
    pub others: u32,
}

/// Where it looks between two glances at the map, one after the other: to the right, and up.
const LOOKS: [(f32, f32); 5] = [(0.0, -0.75), (-1.35, -0.4), (1.35, -0.4), (0.0, -0.35), (std::f32::consts::PI, -0.35)];
/// From the middle of a house to where its roof surely ends.
const ROOF_M: f32 = 7.4;
/// Somebody so near to a house will be at its things first.
const BESIDE_M: f32 = 28.0;

impl Survivor {
    /// Many houses close together are worth a longer way; one with somebody beside it is worth little.
    fn worth_landing(&self, h: (f32, f32), at: (f32, f32)) -> f32 {
        let metres = self.cell_m();
        let beside = self.chart.houses.iter().filter(|o| apart(**o, h) * metres < 70.0).count().min(6) as f32;
        let taken = self.descent.people.iter().any(|(p, when)| apart(*p, h) * metres < BESIDE_M && self.now < when + 20 * u64::from(STEPS_PER_S));
        beside * 60.0 - apart(h, at) * metres - if taken { 500.0 } else { 0.0 }
    }

    fn best_landing(&self, at: (f32, f32), zone: Option<(f32, f32, f32)>) -> Option<(f32, f32)> {
        let inside = |h: &&(f32, f32)| zone.is_none_or(|(x, y, r)| apart(**h, (x, y)) < r * 0.85);
        self.chart.houses.iter().filter(inside).max_by(|a, b| self.worth_landing(**a, at).total_cmp(&self.worth_landing(**b, at))).copied()
    }

    /// How often it took another house on its way down because somebody stood there. For the log.
    pub fn gave_up_houses(&self) -> u32 {
        self.descent.others
    }

    pub(super) fn falls_in(&mut self, signs: &Signs, frame: &GameFrame, look: &Look, metres_up: u32) -> Vec<StepInput> {
        let heading = self.compass_aloft(signs);
        self.goes_on_aloft(heading, metres_up);
        let act = if signs.map_open { self.reads_the_map_aloft(signs, frame, heading, metres_up) } else { self.steers(look, heading, metres_up) };
        // For the next time: how far this brings it, and which way it looks then.
        let turned: i32 = act.iter().filter(|s| !s.has("LeftAlt")).map(|s| s.dx * s.repeat.0 as i32).sum();
        let d = &mut self.descent;
        d.way = Some(heading + turned as f32 * RAD_PER_COUNT);
        d.along = if self.jumped { act.iter().filter(|s| s.has("w")).map(|s| s.repeat.0).sum() } else { 0 };
        let last = act.iter().rev().take_while(|s| s.has("LeftAlt"));
        d.aside = last.fold((0.0, 0.0), |a, s| (a.0 + (s.dx * s.repeat.0 as i32) as f32 * RAD_PER_COUNT, a.1 - (s.dy * s.repeat.0 as i32) as f32 * RAD_PER_COUNT));
        self.peeked = (d.aside.0 != 0.0).then_some(d.aside.0);
        act
    }

    /// It knows how far it turned. One figure of the compass misread before a cloud is no turn; the same other figure three times is, however many
    /// pictures without a figure lie between them: when they had to follow one another, it flew by its first guess half the way down.
    fn compass_aloft(&mut self, signs: &Signs) -> f32 {
        let d = &mut self.descent;
        let own = d.way.unwrap_or(0.0);
        let Some(read) = signs.heading else { return own };
        let beside = turn_between(own, read);
        if !d.known || beside.abs() <= 0.05 {
            (d.known, d.odd) = (true, (0.0, 0));
            return read;
        }
        d.odd = (beside, if d.odd.1 > 0 && turn_between(d.odd.0, beside).abs() < 0.06 { d.odd.1 + 1 } else { 1 });
        if d.odd.1 < 3 {
            return own;
        }
        d.odd = (0.0, 0);
        read
    }

    /// Only `gone` steps of its last act were played, and `missing` of its turns; it looks `aside` now.
    pub(super) fn was_cut_short(&mut self, gone: u32, missing: f32, aside: f32) {
        let d = &mut self.descent;
        let planned = d.aside.0;
        d.along = d.along.min(gone);
        if planned != 0.0 {
            d.aside = (aside, d.aside.1 * aside / planned);
        }
        d.way = d.way.map(|way| way - (missing - (planned - aside)));
    }

    /// Where it must be by now.
    fn goes_on_aloft(&mut self, heading: f32, metres_up: u32) {
        let cell = self.cell_m();
        let gone = (self.now - self.descent.now.min(self.now)) as f32;
        self.descent.now = self.now;
        let d = &mut self.descent;
        let Some(at) = d.at else { return };
        d.at = Some(if self.jumped {
            let far = d.along as f32 * if metres_up > OPENS_AT as u32 { GLIDES } else { CHUTE_GLIDES } / STEPS_PER_S as f32 / cell;
            (at.0 + heading.sin() * far, at.1 + heading.cos() * far)
        } else {
            let v = d.plane.unwrap_or((0.0, 0.0));
            (at.0 + v.0 * gone, at.1 + v.1 * gone)
        });
    }

    fn reads_the_map_aloft(&mut self, signs: &Signs, frame: &GameFrame, heading: f32, metres_up: u32) -> Vec<StepInput> {
        self.asked = 0;
        // It goes on along while it turns the wheel.
        let along = |mut act: Vec<StepInput>, on: bool| { act.iter_mut().filter(|s| on && !s.has("w")).for_each(|s| s.keys.push("w".into())); act };
        let whole = match self.read_whole(signs, frame, heading) {
            Ok(whole) => whole,
            Err(act) => return along(act, self.jumped),
        };
        let (at, zone) = (whole.place, whole.next_zone);
        if let (Some((when, was)), false) = (self.descent.read, self.jumped) {
            // A cell is four metres and the plane flies three a step: over so many steps its speed is known well enough.
            if self.now > when + 10 {
                let n = (self.now - when) as f32;
                self.descent.plane = Some(((at.0 - was.0) / n, (at.1 - was.1) / n));
            }
        }
        if self.jumped || self.descent.read.is_none() || self.descent.plane.is_some() {
            self.descent.read = Some((self.now, at));
        }
        self.descent.at = Some(at);
        let metres = self.cell_m();
        if !self.jumped {
            let house = self.best_landing(at, Some(zone));
            let to_zone = |p: (f32, f32)| (apart(p, (zone.0, zone.1)) - zone.2 * 0.5).max(0.0) * metres;
            let v = self.descent.plane;
            let near = house.filter(|h| apart(*h, at) * metres < self.size_m.min(4000.0) * 0.16);
            // The plane comes no nearer to the zone than it is now.
            let leaves = v.is_some_and(|v| to_zone((at.0 + v.0 * 30.0, at.1 + v.1 * 30.0)) > to_zone(at) + 1.0);
            if self.now > u64::from(DOOR_STEPS) && (near.is_some() || leaves) {
                (self.lands_at, self.jumped) = (near, true);
                self.descent.again = self.now + 45;
                return vec![StepInput::hold(&["f", "m"], 1), StepInput::wait(2)];
            }
            // Until a house of the next square may be in reach, or it is nearest to the zone.
            let nearest = v.and_then(|v| (1..=15).map(|k| k * 6).find(|n| to_zone((at.0 + v.0 * (*n as f32 + 30.0), at.1 + v.1 * (*n as f32 + 30.0))) > to_zone((at.0 + v.0 * *n as f32, at.1 + v.1 * *n as f32)) + 1.0));
            let wait = if v.is_none() { 14 } else { nearest.unwrap_or(45).min(45) }.max((u64::from(DOOR_STEPS) + 1).saturating_sub(self.now) as u32);
            self.descent.again = self.now + u64::from(wait);
            return press("m", 1);
        }
        let best = self.lands_at.or_else(|| self.best_landing(at, Some(zone))).or_else(|| self.best_landing(at, None));
        // Low down the nearest one is taken, whatever was meant.
        let near = |g: (f32, f32)| if metres_up < 60 && apart(g, at) * metres > 60.0 { self.best_landing(at, None).unwrap_or(g) } else { g };
        let goal = best.map(near);
        self.lands_at = goal.filter(|g| self.chart.houses.contains(g));
        let far = goal.map_or(0.0, |g| apart(g, at) * metres);
        // The nearer to the ground and to the house, the sooner it looks again.
        let wait = if goal.is_none() { 20 } else if metres_up > 700 { 170 } else if metres_up > OPENS_AT as u32 { 110 } else if metres_up > 90 { 90 } else { 60 };
        self.descent.again = self.now + wait.max((far / GLIDES * 10.0) as u64).min(170);
        let mut act = vec![StepInput::hold(&["m"], 1)];
        act.extend(self.glides_to(goal.unwrap_or((zone.0, zone.1)), at, heading, metres_up, 14));
        along(act, false)
    }

    /// A turn to the goal and on, for so many steps at most; over it down.
    fn glides_to(&self, goal: (f32, f32), at: (f32, f32), heading: f32, metres_up: u32, longest: u32) -> Vec<StepInput> {
        let high = metres_up > OPENS_AT as u32;
        let (off, far) = super::like::way_to(at, goal, heading);
        let far = far * self.cell_m();
        let speed = if high { GLIDES } else { CHUTE_GLIDES };
        // Beside a house he wants to come down, not on its roof: that ends some eight metres from its middle.
        let on = |off: f32, far: f32| { let mut act = turn(off, &[]); act.push(StepInput::hold(&["w"], ((far / speed * STEPS_PER_S as f32) as u32).clamp(3, longest))); act };
        if far > ROOF_M + 0.7 {
            on(off, far - ROOF_M)
        } else if !high && far < ROOF_M - 0.8 && metres_up < 60 {
            on(if off > 0.0 { off - std::f32::consts::PI } else { off + std::f32::consts::PI }, ROOF_M - far)
        } else if high {
            vec![StepInput::hold(&["LeftShift"], longest)]
        } else {
            vec![StepInput::wait(longest.min(12))]
        }
    }

    fn steers(&mut self, look: &Look, heading: f32, metres_up: u32) -> Vec<StepInput> {
        self.sees_people_below(look, heading, metres_up);
        let metres = self.cell_m();
        let (Some(at), true) = (self.descent.at, self.now < self.descent.again) else {
            // The first press may find the map slow to open; after three it turns a little (ask_map).
            let mut act = self.ask_map();
            act.iter_mut().filter(|_| self.jumped).for_each(|s| s.keys.push("w".into()));
            return act;
        };
        if !self.jumped {
            let left = (self.descent.again - self.now) as u32;
            let mut act = vec![StepInput::wait(1)];
            act.extend(self.looks_about(&[], left.clamp(4, 14)));
            return act;
        }
        if let Some(goal) = self.lands_at {
            // Somebody stands there: another house, if it still comes so far.
            let reach = metres_up.saturating_sub(15) as f32 * if metres_up > OPENS_AT as u32 { 0.9 } else { 0.75 };
            if self.descent.people.iter().any(|(p, _)| apart(*p, goal) * metres < BESIDE_M) {
                let other = self.best_landing(at, None).filter(|h| apart(*h, at) * metres < reach && self.worth_landing(*h, at) > self.worth_landing(goal, at) + 200.0);
                if other.is_some() {
                    self.lands_at = other;
                    self.descent.others += 1;
                }
            }
        }
        let Some(goal) = self.lands_at.or(self.zone_was.map(|z| (z.0, z.1))) else { return self.ask_map() };
        let low = metres_up < 22;
        let mut act = self.glides_to(goal, at, heading, metres_up, if low { 8 } else { 14 });
        if !low {
            // The key goes down while it glides on as before.
            let keys: Vec<String> = act.last().map_or(Vec::new(), |s| s.keys.clone());
            let steps = if keys.iter().any(|k| k == "w") {
                let left = apart(goal, at) * metres / if metres_up > OPENS_AT as u32 { GLIDES } else { CHUTE_GLIDES } * STEPS_PER_S as f32;
                (left as u32).saturating_sub(act.last().map_or(0, |s| s.repeat.0) + 4).min(16)
            } else {
                12
            };
            if steps >= 6 {
                act.extend(self.looks_about(&keys.iter().map(String::as_str).collect::<Vec<_>>(), steps));
            }
        }
        act
    }

    /// Holds the key for free look for so many steps, with what else is held, and looks the next way.
    fn looks_about(&mut self, keys: &[&str], steps: u32) -> Vec<StepInput> {
        let (right, up) = LOOKS[self.descent.turns % LOOKS.len()];
        self.descent.turns += 1;
        let (dx, dy) = ((right / RAD_PER_COUNT) as i32, (-up / RAD_PER_COUNT) as i32);
        let n = ((dx.abs() / MAX_DX + 1).max(dy.abs() / MAX_DY + 1) as u32).min(steps - 1) as i32;
        let held = [keys, &["LeftAlt"]].concat();
        let part = |v: i32, most: i32, i: i32| (v * (i + 1) / n - v * i / n).clamp(-most, most);
        let mut act: Vec<StepInput> = (0..n).map(|i| StepInput { dx: part(dx, MAX_DX, i), dy: part(dy, MAX_DY, i), ..StepInput::hold(&held, 1) }).collect();
        act.push(StepInput { repeat: Repeat((steps - n as u32).max(1)), ..StepInput::hold(&held, 1) });
        act
    }

    /// Where the people stand that its eye shows below. Their direction it knows, and how high it is.
    fn sees_people_below(&mut self, look: &Look, heading: f32, metres_up: u32) {
        let (Some(at), (right, up)) = (self.descent.at, self.descent.aside) else { return };
        let cell = self.cell_m();
        for s in look.sights.iter().filter(|s| s.kind == SightKind::Person) {
            let down = -(up + self.pitch + s.up);
            if down < 0.12 {
                continue;
            }
            // The picture is taken some metres over its feet.
            let (far, way) = ((metres_up as f32 + 3.0) / down.tan() / cell, heading + right + s.right);
            let place = (at.0 + way.sin() * far, at.1 + way.cos() * far);
            self.descent.people.retain(|(p, _)| apart(*p, place) * cell > 12.0);
            self.descent.people.push((place, self.now));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::player::Chart;
    use super::super::senses::{Numb, Sight};
    use super::super::survivor::{play_on, Told};
    use super::super::{Battle, BattleConfig};
    use super::*;
    use rayon::prelude::*;

    #[test]
    fn it_comes_down_beside_a_house_with_its_eyes_open() {
        let flights: Vec<_> = (981_000..981_006u64).into_par_iter().map(|seed| {
            let mut game = Battle::new(seed, BattleConfig { bots: 1, ..BattleConfig::official_close() });
            let mut player = Survivor::of(&game.config);
            while game.aloft().is_some() {
                let until = game.step + 1;
                play_on(&mut game, &mut player, &mut Numb, until, Told { people: true, things: true, ways: true, sounds: true }, false).unwrap();
            }
            game.truth()
        }).collect();
        for t in &flights {
            assert!(t.flight_map_open_s < t.flight_s / 3.0 && t.flight_map_open_s > 0.0 && t.free_look_s > 6.0, "map {} s, looked about {} s of {} s", t.flight_map_open_s, t.free_look_s, t.flight_s);
            assert!(t.landed_from_house_m.unwrap() < 10.0, "{:?} m from a house", t.landed_from_house_m);
        }
    }

    /// On its way down 150 m over a village with three houses, and it wants the first.
    fn over_a_village() -> Survivor {
        let mut player = Survivor::of(&BattleConfig::official_close());
        player.chart = Chart::default();
        player.chart.houses = vec![(100.0, 100.0), (112.0, 100.0), (100.0, 118.0)];
        (player.jumped, player.lands_at, player.now) = (true, Some((100.0, 100.0)), 900);
        player.descent = Descent { at: Some((100.0, 90.0)), now: 900, way: Some(0.0), known: true, again: 2000, ..Descent::default() };
        player
    }

    fn signs(heading: Option<f32>) -> Signs {
        Signs { heading, aloft: Some(150), health: 100.0, ..Signs::default() }
    }

    fn empty() -> GameFrame {
        GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] }
    }

    #[test]
    fn with_somebody_beside_the_house_it_wants_it_takes_another_one() {
        let ahead = 10.0 * over_a_village().cell_m();
        let look = |right: f32| Look { sights: vec![Sight { kind: SightKind::Person, right, up: -(153.0 / ahead).atan() }], ..Look::default() };
        let mut player = over_a_village();
        player.falls_in(&signs(Some(0.0)), &empty(), &Look::default(), 150);
        assert_eq!((player.lands_at, player.gave_up_houses()), (Some((100.0, 100.0)), 0));
        let mut player = over_a_village();
        player.falls_in(&signs(Some(0.0)), &empty(), &look(0.0), 150);
        assert!(player.gave_up_houses() == 1 && player.lands_at != Some((100.0, 100.0)), "{:?}", player.lands_at);
        // Seen with the head turned aside he stands somewhere else, and the look aside is no turn of the body.
        let mut player = over_a_village();
        player.descent.aside = (1.2, 0.0);
        player.falls_in(&signs(Some(0.0)), &empty(), &look(0.0), 150);
        assert_eq!(player.gave_up_houses(), 0);
        let (p, _) = player.descent.people[0];
        assert!((p.0 - 109.3).abs() < 0.5 && (p.1 - 93.6).abs() < 0.5, "{p:?}");
    }

    #[test]
    fn an_act_cut_short_is_not_taken_for_a_whole_one() {
        let mut player = Survivor::default();
        (player.descent.way, player.descent.along, player.descent.aside) = (Some(1.0), 30, (2.0, -0.4));
        // Ten steps were played: none of the look aside, and half a turn of 0.3 is missing too.
        player.was_cut_short(10, 2.3, 0.0);
        let d = &player.descent;
        assert!(d.along == 10 && d.aside == (0.0, 0.0) && (d.way.unwrap() - 0.7).abs() < 1e-5, "{:?} {} {:?}", d.way, d.along, d.aside);
    }

    #[test]
    fn a_misread_compass_is_no_turn_and_a_look_aside_is_none_either() {
        let mut player = over_a_village();
        for (read, own) in [(Some(0.0), 0.0f32), (Some(2.5), 0.0), (None, 0.0), (Some(1.0), 0.0)] {
            player.descent.way = Some(own);
            assert!(turn_between(player.compass_aloft(&signs(read)), own).abs() < 0.06, "{read:?}");
        }
        // The same other figure three times in a row is right.
        player.descent.odd = (0.0, 0);
        let mut says = |read: Option<f32>| { player.descent.way = Some(0.0); player.compass_aloft(&signs(read)) };
        let said = [Some(2.0), None, Some(2.0), None, None, Some(2.0)].map(&mut says);
        assert_eq!(said, [0.0, 0.0, 0.0, 0.0, 0.0, 2.0], "pictures without a figure say nothing against it");
        assert_eq!([Some(1.0), Some(2.0), Some(-1.0), Some(2.5)].map(&mut says), [0.0; 4], "every time another one");
        // Till it has read one it only guesses.
        let mut player = Survivor::of(&BattleConfig::official_close());
        assert_eq!([None, Some(2.0), Some(0.7)].map(|read| { let way = player.compass_aloft(&signs(read)); player.descent.way = Some(way); way }), [0.0, 2.0, 2.0]);
        let mut player = over_a_village();
        let act = player.falls_in(&signs(Some(0.0)), &empty(), &Look::default(), 150);
        assert!(act.iter().any(|s| s.has("LeftAlt") && s.has("w")) && player.descent.way.unwrap().abs() < 0.05);
        let act = player.falls_in(&signs(Some(0.0)), &empty(), &Look::default(), 140);
        let aside: i32 = act.iter().filter(|s| s.has("LeftAlt")).map(|s| s.dx * s.repeat.0 as i32).sum();
        assert!(aside != 0 && (player.peeked.unwrap() - aside as f32 * RAD_PER_COUNT).abs() < 1e-4 && player.descent.way.unwrap().abs() < 0.05, "{aside}");
    }
}
