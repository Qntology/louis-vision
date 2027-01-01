//! The drone that follows by itself. One short press sends it up, and no box stays in the hands: the rifle is up and can be used. It keeps behind him, a little
//! over his head and to one side, looks where he looks, turns with him without haste, and weaves a little from side to side, for that is where its depth
//! comes from (two pictures some tenths of a metre apart, [`super::drone_depth`]). The same key calls it back. Another key puts its picture before his eyes in
//! place of his own camera's, and back; he plays on meanwhile. So the view from behind exists only while a drone is there, and it costs what one costs: it
//! hums, it can be seen and shot down, a side has one in the air, and its battery ends.
//!
//! It does not know the island. What is about it it feels by the depth of its two cameras, here as rays with the error that was measured for them
//! (matched pictures would take a second of computing for every one of play), and remembers for some seconds. By that it comes nearer before a wall, changes
//! its side or goes higher. What it has not felt it runs into, as the other drones do, and slides along. That he has gone under a roof it is told by the
//! beacon he wears (assumed, as all numbers here).

use super::drone::{Drone, Goes};
use super::drone_depth::TWINS_M;
use super::world::{turn_between, Battle};
use super::{StepInput, STEPS_PER_S, STEP_S};

/// Sends it up behind him and calls it back; and puts its picture before his eyes or his own again.
pub const KEY: &str = "k";
pub const SHOWS: &str = "l";

/// So far behind him, over his feet and to the side.
pub const BACK_M: f32 = 4.0;
pub const OVER_M: f32 = 2.5;
pub const SIDE_M: f32 = 1.0;
/// It is told to weave so far to either side, once to and fro in so many steps. It is half as far behind that: from end to end it comes some 0.85 m.
pub const WEAVES_M: f32 = 0.9;
const WEAVE: u64 = 2 * STEPS_PER_S as u64;
/// Who runs faster than this is only followed.
const TOO_FAST: f32 = 4.5;
/// Seconds it is behind his turns, and how far before him the point lies that it looks at.
const TURNS_S: f32 = 0.32;
const AHEAD_M: f32 = 13.0;
/// It keeps so far from what it has felt, and is never nearer behind him than this.
const CLEAR_M: f32 = 0.55;
const NEAREST_M: f32 = 1.1;
/// It feels every so many steps, so far, and remembers so long and so much.
const FEELS: u64 = 5;
const FEELS_M: f32 = 14.0;
const REMEMBERS: u64 = 5 * STEPS_PER_S as u64;
/// Lost behind something and so far off it goes over everything to him.
const LOST_M: f32 = 11.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follow {
    /// 1: over his right shoulder; -1: over his left.
    pub side: f32,
    /// More than usual over him, and how far behind him it may be for what it has felt.
    pub higher: f32,
    pub free: f32,
    /// He is under a roof: it hangs where it was.
    pub waits: bool,
    /// How far up he looks, as it has followed that.
    pub up: f32,
    pub weaves: bool,
}

impl Default for Follow {
    fn default() -> Self {
        Follow { side: 1.0, higher: 0.0, free: BACK_M, waits: false, up: 0.0, weaves: true }
    }
}

/// What one of them has felt: where, and when.
#[derive(Clone, Debug, Default)]
pub struct Felt {
    pub by: usize,
    points: Vec<([f32; 3], u64)>,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Felt {
    /// How far from `a` towards `b` it may go by what it has felt.
    fn free(&self, a: [f32; 3], b: [f32; 3]) -> f32 {
        let d = sub(b, a);
        let long = dot(d, d).sqrt().max(0.01);
        let way = d.map(|v| v / long);
        let near = |p: &[f32; 3]| {
            let v = sub(*p, a);
            let t = dot(v, way);
            (t > 0.35 && t < long + CLEAR_M && dot(v, v) - t * t < CLEAR_M * CLEAR_M * 0.7).then_some(t - CLEAR_M)
        };
        self.points.iter().filter_map(|p| near(&p.0)).fold(long, f32::min).max(0.0)
    }
}

impl Battle {
    /// His drone, if it follows him.
    pub fn follower(&self) -> Option<&Drone> {
        self.follower_of(self.me)
    }

    fn follower_of(&self, i: usize) -> Option<&Drone> {
        self.drones.iter().find(|d| d.by == i && d.goes == Goes::Follows)
    }

    /// The two keys, for whoever holds no box.
    pub(super) fn follow_keys(&mut self, input: &StepInput) {
        if !self.config.drones {
            return;
        }
        if self.pressed(input, KEY) {
            self.sends_it_to_follow();
        }
        if self.pressed(input, SHOWS) {
            let shows = !self.fighters[self.me].kit.pack.shows && self.follower().is_some();
            self.fighters[self.me].kit.pack.shows = shows;
        }
    }

    fn sends_it_to_follow(&mut self) {
        let i = self.me;
        if let Some(d) = self.drones.iter_mut().find(|d| d.by == i && d.is_whole()) {
            d.goes = if d.goes == Goes::Follows { Goes::Home(0) } else { Goes::Follows };
            (d.follow, d.round) = (Follow::default(), self.fighters[i].yaw);
            self.fighters[i].kit.pack.shows = false;
            return;
        }
        // Up it goes as by hand, and the box is put away again at once: he throws it up with one hand.
        if self.takes_the_box(i) {
            self.fighters[i].kit.pack.flies = false;
            if let Some(d) = self.drones.iter_mut().find(|d| d.by == i) {
                d.goes = Goes::Follows;
            }
            self.felt.retain(|f| f.by != i);
            self.felt.push(Felt { by: i, points: Vec::new() });
        }
    }

    /// Whether a roof is over him.
    fn is_under_a_roof(&self, i: usize) -> bool {
        let f = &self.fighters[i];
        self.houses.iter().any(|h| f.x > h.lo[0] && f.x < h.hi[0] && f.z > h.lo[1] && f.z < h.hi[1]) && self.first_solid([f.x, f.y + 1.9, f.z], [0.0, 1.0, 0.0], 12.0) < 11.9
    }

    /// Its eyes: rays over its picture, each as wrong as a match of its two cameras is at such a distance.
    fn feels(&mut self, d: &Drone) {
        if (self.step + d.by as u64) % FEELS != 0 {
            return;
        }
        let (way, up) = d.gaze();
        let (s, c, su, cu) = (way.sin(), way.cos(), up.sin(), up.cos());
        let mut news = Vec::new();
        for y in -4i32..=4 {
            for x in -8i32..=8 {
                // Other rays every time.
                let turn = |n: u64| sandbox_world::rng::hash2(self.step ^ n, x, y) as u32 as f32 / u32::MAX as f32 - 0.5;
                let (a, b) = ((x as f32 + turn(1)) / 8.5, (y as f32 + turn(2)) / 8.0);
                let v = [s * cu - s * su * b + c * a, su + cu * b, c * cu - c * su * b - s * a];
                let long = dot(v, v).sqrt();
                let v = v.map(|k| k / long);
                let far = self.first_solid(d.at, v, FEELS_M);
                if far < FEELS_M - 0.01 && turn(3) < 0.4 {
                    let wrong = far * far * 0.09 / (256.0 * TWINS_M);
                    let t = far + wrong * 3.0 * (turn(4) + turn(5));
                    news.push(([0, 1, 2].map(|k| d.at[k] + v[k] * t), self.step));
                }
            }
        }
        let now = self.step;
        if !self.felt.iter().any(|f| f.by == d.by) {
            self.felt.push(Felt { by: d.by, points: Vec::new() });
        }
        if let Some(f) = self.felt.iter_mut().find(|f| f.by == d.by) {
            f.points.retain(|p| now < p.1 + REMEMBERS);
            f.points.extend(news);
        }
    }

    /// Where it wants to be this step. It turns with him meanwhile.
    pub(super) fn follows_him(&mut self, d: &mut Drone) -> [f32; 3] {
        self.feels(d);
        let f = &self.fighters[d.by];
        let part = 1.0 - (-STEP_S / TURNS_S).exp();
        d.round = turn_between(0.0, d.round + turn_between(d.round, f.yaw) * part);
        d.follow.up += (f.pitch.clamp(-0.6, 0.5) - d.follow.up) * part;
        let eye = f.eye();
        let (s, c) = d.round.sin_cos();
        // Over his shoulder at what he looks at.
        d.about = [eye[0] + s * AHEAD_M, eye[1] - 0.6 + d.follow.up.tan() * AHEAD_M, eye[2] + c * AHEAD_M];
        let away = (d.at[0] - f.x).hypot(d.at[2] - f.z);
        d.follow.waits = self.is_under_a_roof(d.by);
        if d.follow.waits {
            return d.at;
        }
        let head = [f.x, f.y + super::world::EYE[f.stance.min(2)] + 0.35, f.z];
        let speed = d.speed[0].hypot(d.speed[2]);
        let weave = if d.follow.weaves && speed < TOO_FAST { WEAVES_M * (std::f32::consts::TAU * (self.step % WEAVE) as f32 / WEAVE as f32).sin() } else { 0.0 };
        let place = |side: f32, higher: f32| {
            let aside = side * SIDE_M + weave;
            // Who lies is looked at from lower down, but his cover still has to be looked over.
            let over = OVER_M + higher - [0.0, 0.3, 0.7][f.stance.min(2)];
            [f.x - s * BACK_M + c * aside, f.y + over, f.z - c * BACK_M - s * aside]
        };
        let felt = self.felt.iter().find(|k| k.by == d.by);
        let free = |p: [f32; 3]| felt.map_or(BACK_M, |k| k.free(head, p));
        let usual = free(place(d.follow.side, 0.0));
        let long = |p: [f32; 3]| { let v = sub(p, head); dot(v, v).sqrt() };
        // As it is, over the other shoulder, or higher: what leaves it the farthest behind him. It changes only for something.
        let ways = [(d.follow.side, d.follow.higher, 0.5), (d.follow.side, 0.0, 0.3), (-d.follow.side, 0.0, 0.0), (d.follow.side, 1.0, 0.0), (-d.follow.side, 1.0, -0.2), (d.follow.side, 2.0, -0.3)];
        let worth = |w: &(f32, f32, f32)| (free(place(w.0, w.1)).min(4.2) - 0.25 * w.1) + w.2;
        let best = if usual > 0.9 * long(place(d.follow.side, 0.0)) { ways[1] } else { *ways.iter().max_by(|a, b| worth(a).total_cmp(&worth(b))).expect("there are some") };
        (d.follow.side, d.follow.higher) = (best.0, best.1);
        let to = place(best.0, best.1);
        let (far, may) = (long(to), free(to));
        // Near at once, and out again slowly.
        d.follow.free = if may < d.follow.free { may } else { (d.follow.free + 2.0 * STEP_S).min(may) }.max(NEAREST_M);
        if away > LOST_M {
            return [f.x, self.land.surface(d.at[0], d.at[2]).max(f.y) + 8.0, f.z];
        }
        let part = (d.follow.free / far).min(1.0);
        [0, 1, 2].map(|k| head[k] + (to[k] - head[k]) * part)
    }

}

#[cfg(test)]
mod tests {
    use super::super::drone::LASTS;
    use super::super::BattleConfig;
    use super::*;

    fn plain() -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 600.0, bots: 2, like: false, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green, b.air) = (true, true, None, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        b.stand(0, (300.0, 300.0), 0);
        b.stand(1, (300.0, 560.0), 0);
        b.stand(2, (20.0, 20.0), 0);
        for f in b.fighters.iter_mut() {
            (f.armed, f.mag, f.spare, f.yaw) = (true, 30, 90, 0.0);
            f.stays_put();
        }
        b.fighters[1..].iter_mut().for_each(|f| f.lets_him_stand());
        (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (1, LASTS);
        b
    }

    fn up(b: &mut Battle) {
        b.act_unseen(&[StepInput::hold(&[KEY], 1), StepInput::wait(90)]).unwrap();
        assert!(b.follower().is_some(), "{:?}", b.drones);
    }

    #[test]
    fn one_press_sends_it_behind_him_and_his_rifle_fires_meanwhile() {
        let mut b = plain();
        up(&mut b);
        let (f, d) = (b.player(), *b.follower().unwrap());
        assert!((d.at[2] - f.z + BACK_M).abs() < 0.8 && (d.at[0] - f.x).abs() < SIDE_M + WEAVES_M + 0.3 && (1.8..3.2).contains(&(d.at[1] - f.y)), "{d:?}");
        assert!(!f.kit.pack.flies && b.sees_from_above().is_none());
        let mag = f.mag;
        b.act_unseen(&[StepInput { buttons: vec!["0".into()], ..StepInput::wait(6) }]).unwrap();
        assert!(b.player().mag < mag);
        b.act_unseen(&[StepInput::hold(&[KEY], 1), StepInput::wait(150)]).unwrap();
        assert!(b.drones.is_empty() && b.player().kit.pack.drone == 1, "{:?}", b.drones);
    }

    /// The published list has 45 names and these two are not among them: by every rule without drones they are refused, and nothing happens.
    #[test]
    fn by_the_published_rules_the_two_keys_do_not_exist() {
        use super::super::{check_act, FIELD_KEYS, KEYS};
        const PUBLISHED: [&str; 45] = [
            "Space", "1", "2", "3", "4", "a", "d", "e", "f", "q", "w", "s", "z", "DownArrow", "UpArrow", "LeftArrow", "RightArrow", "LeftShift", "RightShift", "LeftControl", "LeftAlt", "c", "x", "r", "g", "v", "Tab", "5", "0", "6",
            "7", "8", "9", "m", "b", "t", "GraveAccent", "Semicolon", "Apostrophe", "Escape", "Minus", "Equal", "CapsLock", "i", "h",
        ];
        assert_eq!(KEYS, PUBLISHED);
        for config in [BattleConfig::default(), BattleConfig::official_like(), BattleConfig::official_close()] {
            assert!(!config.drones);
            let mut b = Battle::new(7, BattleConfig { bots: 1, size_m: 500.0, ..config });
            for key in FIELD_KEYS {
                assert!(check_act(&[StepInput::hold(&[key], 1)]).is_err());
                let (step, drones) = (b.step, b.drones.len());
                assert!(b.act(&[StepInput::hold(&[key], 1)]).is_err());
                assert_eq!((b.step, b.drones.len()), (step, drones));
            }
        }
    }

    #[test]
    fn its_picture_comes_and_goes_with_a_key_and_his_feet_go_on() {
        let mut b = plain();
        up(&mut b);
        b.act_unseen(&[StepInput::hold(&[SHOWS], 1)]).unwrap();
        assert!(b.sees_from_above().is_some() && b.worn_camera().is_none());
        let z = b.player().z;
        b.act_unseen(&[StepInput::hold(&["w"], 30)]).unwrap();
        assert!(b.player().z > z + 2.0);
        b.act_unseen(&[StepInput::hold(&[SHOWS], 1)]).unwrap();
        assert!(b.sees_from_above().is_none() && b.worn_camera().is_some() && b.follower().is_some());
    }

    #[test]
    fn it_follows_a_walk_with_a_turn_without_a_jerk() {
        let mut b = plain();
        up(&mut b);
        let (mut most, mut last) = (0.0f32, (b.follower().unwrap().at, b.follower().unwrap().gaze().0));
        for k in 0..240 {
            let dx = if (80..110).contains(&k) { 24 } else { 0 };
            b.act_unseen(&[StepInput { dx, ..StepInput::hold(&["w"], 1) }]).unwrap();
            let d = b.follower().unwrap();
            let now = (d.at, d.gaze().0);
            let step = sub(now.0, last.0);
            assert!(dot(step, step).sqrt() < 0.45, "step {k}: {step:?}");
            most = most.max(turn_between(last.1, now.1).abs());
            last = now;
        }
        let (f, d) = (b.player(), b.follower().unwrap());
        let behind = (d.at[0] - f.x) * f.yaw.sin() + (d.at[2] - f.z) * f.yaw.cos();
        assert!(most < 0.09 && (-5.5..-2.5).contains(&behind), "turned by {most} in a step, {behind} m behind");
    }

    #[test]
    fn nobody_has_two_and_a_side_has_one() {
        let mut b = plain();
        (b.fighters[0].side, b.fighters[1].side) = (1, 1);
        (b.fighters[1].kit.pack.drone, b.fighters[1].kit.pack.left) = (1, LASTS);
        // Who stands there bandages himself, and flies nothing meanwhile.
        b.fighters[1].heal_left = 0;
        assert!(b.takes_the_box(1));
        b.act_unseen(&[StepInput::hold(&[KEY], 1), StepInput::wait(40)]).unwrap();
        assert!(b.follower().is_none());
    }

    #[test]
    fn it_waits_outside_when_he_goes_under_a_roof_and_stays_out_of_the_walls() {
        let mut b = Battle::new(981_101, BattleConfig { size_m: 500.0, bots: 1, like: false, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.air) = (true, true, None);
        b.fighters[1].lets_him_stand();
        let h = b.houses[0].clone();
        let (x, z) = ((h.lo[0] + h.hi[0]) / 2.0, h.lo[1] - 7.0);
        b.stand(0, (x, z), 0);
        (b.fighters[0].yaw, b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (0.0, 1, LASTS);
        up(&mut b);
        // Set down inside, as if he had gone in.
        b.stand(0, (x, (h.lo[1] + h.hi[1]) / 2.0), 0);
        b.act_unseen(&[StepInput::wait(60)]).unwrap();
        let d = b.follower().unwrap();
        assert!(d.follow.waits && !(d.at[0] > h.lo[0] && d.at[0] < h.hi[0] && d.at[2] > h.lo[1] && d.at[2] < h.hi[1]), "{d:?}");
        b.stand(0, (x, z), 0);
        b.act_unseen(&[StepInput::wait(120)]).unwrap();
        let (f, d) = (b.player(), b.follower().unwrap());
        assert!(!d.follow.waits && (d.at[0] - f.x).hypot(d.at[2] - f.z) < 6.0, "{d:?}");
    }
}
