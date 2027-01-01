//! Nobody is at his full speed at once, and nobody stops at once, where the rules have `inertia`: his legs push him from the speed and the way that he has to
//! those he wants, so much in a second, less with a heavy load, and on what is wet or steep less still. Who lets go of the keys runs out. Somebody who sets his
//! feet with care, to a door he kicks or to the edge of a wall, still gets to the very place.
//!
//! How fast a grown man gathers speed in boots and how hard he brakes is assumed after what is published of runners: 0 to 5 m/s in the first second without a
//! load, and 7 to 8 m/s2 to a stop.

use super::world::Battle;
use super::{STEP_S, STEPS_PER_S};

const GATHERS: f32 = 6.0;
const BRAKES: f32 = 8.0;
/// Kilograms that halve what his legs can do beyond what everybody carries.
const HALVES_KG: f32 = 45.0;
const EASY_KG: f32 = 14.0;
/// Slower than that he stands.
const STANDS: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default)]
pub struct Momentum {
    /// Metres a second, along x and z.
    pub v: [f32; 2],
    /// His legs had their say in this step.
    pub(super) pushes: bool,
    /// He stands in a puddle or in mud: his boots slide.
    pub(super) slips: bool,
    /// How his speed changed in the last steps, metres in a second each second: his body leans into it.
    pub pulls: [f32; 2],
    /// His speed a step ago.
    last: [f32; 2],
    /// When he last ran into a table or a chair.
    pub(super) knocked: u64,
}

impl Momentum {
    pub fn fast(&self) -> f32 {
        self.v[0].hypot(self.v[1])
    }
}

/// From one speed towards another, no more than so much at once.
pub fn towards(v: [f32; 2], want: [f32; 2], most: f32) -> [f32; 2] {
    let d = [want[0] - v[0], want[1] - v[1]];
    let far = d[0].hypot(d[1]);
    if far <= most { want } else { [v[0] + d[0] / far * most, v[1] + d[1] / far * most] }
}

/// What a player can know of his own legs: how they gather speed with an easy load, and how he runs out. He reckons with it how long to hold a key.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Legs {
    /// The rules have inertia. Without it he is at his speed at once.
    pub gathers: bool,
}

impl Legs {
    /// His speed after one more step with the keys for `want`, metres a second.
    pub fn next(self, v: [f32; 2], want: [f32; 2]) -> [f32; 2] {
        if !self.gathers {
            return want;
        }
        let fast = |v: [f32; 2]| v[0].hypot(v[1]);
        let along = fast(want) > 0.0 && v[0] * want[0] + v[1] * want[1] >= 0.0 && fast(v) <= fast(want);
        let now = towards(v, want, if along { GATHERS } else { BRAKES } * STEP_S);
        if fast(want) == 0.0 && fast(now) < STANDS { [0.0; 2] } else { now }
    }

    /// Metres that so many steps with a key bring him, running out and all, if he goes that way with `from` metres a second already.
    pub fn come(self, steps: u32, pace: f32, from: f32) -> f32 {
        let (mut v, mut m) = ([from, 0.0], 0.0);
        for k in 0..steps + 60 {
            v = self.next(v, [if k < steps { pace } else { 0.0 }, 0.0]);
            m += v[0] * STEP_S;
        }
        m
    }

    /// For how many steps to hold a key to come as near to so many metres as can be.
    pub fn steps_for(self, metres: f32, pace: f32, from: f32) -> u32 {
        if !self.gathers {
            return (metres / pace * STEPS_PER_S as f32).round().max(0.0) as u32;
        }
        let over = self.steps_past(metres, pace, from);
        if over > 0 && metres - self.come(over - 1, pace, from) < self.come(over, pace, from) - metres { over - 1 } else { over }
    }

    /// The same, and no less than that.
    pub fn steps_past(self, metres: f32, pace: f32, from: f32) -> u32 {
        if !self.gathers {
            return (metres / pace * STEPS_PER_S as f32).ceil().max(0.0) as u32;
        }
        (0..300).find(|n| self.come(*n, pace, from) >= metres).unwrap_or(300)
    }

    /// Steps till he stands again.
    pub fn runs_out(self, pace: f32) -> u32 {
        if self.gathers { (pace / BRAKES * STEPS_PER_S as f32).ceil() as u32 } else { 0 }
    }
}

impl Battle {
    /// How hard somebody can push off where he stands: gathering speed, and braking.
    fn grip(&self, i: usize) -> [f32; 2] {
        let f = &self.fighters[i];
        let kg = if i == self.me { self.raid.as_ref().map_or(0.0, |r| r.bag.kg()) + self.worn_kg() } else { EASY_KG };
        let load = 1.0 / (1.0 + (kg - EASY_KG).max(0.0) / HALVES_KG);
        // In a crouch the legs are bent and short of way.
        let low = if f.level() > 0.5 { 0.75 } else { 1.0 };
        let wet = if f.momentum.slips { 0.65 } else { 1.0 };
        [GATHERS * load * low * wet, BRAKES * load * wet]
    }

    /// The way and the speed that come of what he wants, in this step.
    pub(super) fn gathers(&mut self, i: usize, way: f32, speed: f32) -> (f32, f32) {
        if !self.config.inertia {
            return (way, speed);
        }
        let [gathers, brakes] = self.grip(i);
        let f = &mut self.fighters[i];
        f.momentum.pushes = true;
        if f.swims || f.stance == 2 {
            f.momentum.v = [way.sin() * speed, way.cos() * speed];
            return (way, speed);
        }
        let (v, want) = (f.momentum.v, [way.sin() * speed, way.cos() * speed]);
        // Against his own way he brakes, along it he gathers.
        let along = v[0] * want[0] + v[1] * want[1] >= 0.0 && f.momentum.fast() <= speed;
        let now = towards(v, want, if along { gathers } else { brakes } * STEP_S);
        f.momentum.v = now;
        (now[0].atan2(now[1]), now[0].hypot(now[1]))
    }

    /// What became of it: a wall takes what went into it.
    pub(super) fn came_to(&mut self, i: usize, by: [f32; 2]) {
        if self.config.inertia {
            self.fighters[i].momentum.v = by.map(|m| m / STEP_S);
        }
    }

    /// Everybody whose legs did nothing in this step runs out.
    pub(super) fn all_run_out(&mut self) {
        if !self.config.inertia {
            return;
        }
        for i in 0..self.fighters.len() {
            let brakes = self.grip(i)[1];
            let f = &mut self.fighters[i];
            let busy = !f.alive || f.vault.is_some() || f.is_kicking() || f.flies > 0 || f.swims || f.stance == 2 || f.lands.is_some();
            let was = f.momentum.last;
            if busy {
                f.momentum = Momentum { slips: f.momentum.slips, knocked: f.momentum.knocked, ..Momentum::default() };
                continue;
            }
            if !std::mem::take(&mut f.momentum.pushes) && f.momentum.fast() > 0.0 {
                let v = towards(f.momentum.v, [0.0; 2], brakes * STEP_S);
                f.momentum.v = v;
                if v[0].hypot(v[1]) < STANDS {
                    f.momentum.v = [0.0; 2];
                } else {
                    self.steps_by(i, [v[0] * STEP_S, v[1] * STEP_S], v[0].hypot(v[1]));
                }
            }
            let f = &mut self.fighters[i];
            let pulls = [0, 1].map(|k| (f.momentum.v[k] - was[k]) * STEPS_PER_S as f32);
            f.momentum.last = f.momentum.v;
            f.momentum.pulls = [0, 1].map(|k| f.momentum.pulls[k] + (pulls[k] - f.momentum.pulls[k]) * 0.3);
        }
    }

    /// How fast he is really going, of a speed that he was asked for: who has just begun is not stuck.
    pub(super) fn has_got_to(&self, i: usize, speed: f32) -> f32 {
        if self.config.inertia { speed.min(self.fighters[i].momentum.fast()) } else { speed }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig, StepInput};
    use super::*;

    fn runner(inertia: bool) -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, like: false, drones: false, inertia, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        b.stand(0, (200.0, 200.0), 0);
        b.fighters[1].alive = false;
        b.fighters[0].yaw = 0.0;
        b.fighters[0].stays_put();
        b
    }

    fn at(b: &Battle) -> [f32; 2] {
        [b.player().x, b.player().z]
    }

    /// What he reckons of his own legs is what becomes of them: from one step to a run, and with somebody who holds another key before he stands.
    #[test]
    fn he_knows_how_far_his_legs_bring_him() {
        let legs = Legs { gathers: true };
        for (metres, keys, pace) in [(0.3f32, vec!["d"], 4.7f32), (0.8, vec!["a"], 4.7), (2.5, vec!["w"], 4.7), (4.0, vec!["w", "LeftShift"], 6.01)] {
            let mut b = runner(true);
            b.fighters[0].armed = true;
            let from = at(&b);
            let n = legs.steps_for(metres, pace, 0.0);
            b.act_unseen(&[StepInput::hold(&keys, n), StepInput::wait(40)]).unwrap();
            let came = (at(&b)[0] - from[0]).hypot(at(&b)[1] - from[1]);
            assert!((came - metres).abs() < 0.12 && (came - legs.come(n, pace, 0.0)).abs() < 0.06, "{metres} {n}: {came} {}", legs.come(n, pace, 0.0));
        }
        assert_eq!((Legs::default().steps_for(0.47, 4.7, 0.0), Legs::default().come(3, 4.7, 0.0) > 0.46), (3, true));
    }

    #[test]
    fn it_takes_a_second_to_be_fast_and_some_steps_to_stop() {
        let mut b = runner(true);
        let mut fast = Vec::new();
        for _ in 0..45 {
            b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 1)]).unwrap();
            fast.push(b.player().momentum.fast());
        }
        assert!(fast[2] < 1.0 && fast[14] > 2.0 && fast[14] < 3.5 && fast[44] > 4.4, "{fast:.1?}");
        // Let go he runs out: a metre or two, and then he stands.
        let (from, v) = (at(&b), fast[44]);
        let mut steps = 0;
        while b.player().momentum.fast() > 0.0 {
            b.act_unseen(&[StepInput::wait(1)]).unwrap();
            steps += 1;
        }
        let out = (at(&b)[1] - from[1]).hypot(at(&b)[0] - from[0]);
        assert!((0.7..1.3).contains(&(out / (v * v / (2.0 * BRAKES)))) && steps > 10 && !b.player().moving, "{out:.2} m in {steps} steps from {v:.1}");
        // Without it he is there at once, as ever.
        let mut b = runner(false);
        b.act_unseen(&[StepInput::hold(&["w"], 1)]).unwrap();
        let one = at(&b)[1] - 200.0;
        b.act_unseen(&[StepInput::hold(&["w"], 1)]).unwrap();
        assert!((at(&b)[1] - 200.0 - 2.0 * one).abs() < 1e-3 && b.player().momentum.fast() == 0.0);
    }

    #[test]
    fn who_turns_back_at_a_run_first_slides_on() {
        let mut b = runner(true);
        b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 60)]).unwrap();
        let from = at(&b)[1];
        b.act_unseen(&[StepInput::hold(&["s"], 6)]).unwrap();
        assert!(at(&b)[1] > from + 0.5, "{}", at(&b)[1] - from);
        b.act_unseen(&[StepInput::hold(&["s"], 60)]).unwrap();
        assert!(at(&b)[1] < from, "and then he goes back");
        // A corner at a run is no corner of his way: he is carried out of it.
        let mut b = runner(true);
        b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 60)]).unwrap();
        let from = at(&b);
        b.act_unseen(&[StepInput::hold(&["d"], 12)]).unwrap();
        assert!(at(&b)[1] > from[1] + 0.8 && at(&b)[0] > from[0] + 0.1);
    }

    #[test]
    fn a_load_makes_him_slower_to_start_and_a_wall_stops_him_dead() {
        let first = |kg: bool| {
            let mut b = runner(true);
            b.config.whole = true;
            b.begins_whole(Vec::new());
            b.raid.as_mut().unwrap().lying.clear();
            if kg {
                let heavy = super::super::wares::WARES.iter().position(|w| w.name == "scrap steel").unwrap() as u8;
                (0..5).for_each(|_| { b.raid.as_mut().unwrap().bag.takes(heavy, true, 0.0); });
            }
            b.act_unseen(&[StepInput::hold(&["w"], 10)]).unwrap();
            b.player().momentum.fast()
        };
        let (light, heavy) = (first(false), first(true));
        assert!(heavy < light * 0.9, "{heavy} {light}");
        let mut b = runner(true);
        b.sets_up(vec![super::super::world::Block { lo: [190.0, 206.0], hi: [210.0, 207.0], y: [-1.0, 3.0], solid: super::super::world::Solid::Wall }]);
        b.stand(0, (200.0, 200.0), 0);
        b.fighters[0].yaw = 0.0;
        b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 120)]).unwrap();
        assert!(b.player().z < 206.0 && b.player().momentum.fast() < 0.3, "{} {}", b.player().z, b.player().momentum.fast());
    }

    /// Somebody else goes to one of eight sides for so many steps, as the game moves him, and is looked at from before him, a little aslant.
    fn seen_going(way: f32, speed: f32, aims: bool, steps: u32, stance: usize) -> Battle {
        let mut b = runner(true);
        (b.third, b.config.body_camera, b.config.graded) = (false, false, true);
        b.fighters[1].alive = true;
        b.stand(1, (200.0, 200.0), stance);
        let f = &mut b.fighters[1];
        (f.armed, f.mag, f.gun, f.yaw, f.raised) = (true, 30, 0, 0.0, if aims { 1.0 } else { 0.0 });
        f.stays_put();
        for _ in 0..steps {
            if speed > 0.0 { b.walk(1, way, speed); }
            b.all_run_out();
            b.step += 1;
            let slot = (b.step % super::super::world::TRAIL as u64) as usize;
            let f = &mut b.fighters[1];
            f.trail[slot] = (f.x, f.z);
            f.raised = if aims { 1.0 } else { 0.0 };
            f.legs_go(true, false);
        }
        b
    }

    /// For the eye: SHOW=FOLDER writes one picture for every way he goes.
    #[test]
    fn whoever_runs_leans_into_it_and_his_head_stays_where_a_round_meets_it() {
        use super::super::figure::people::{pose_of, Doing};
        let pose = |b: &Battle| {
            let f = &b.fighters[1];
            pose_of(5, f, 1, Doing { raised: f.raised, detailed: true, ..Doing::default() }, [0.0; 2])
        };
        if let Some(folder) = std::env::var_os("SHOW") {
            for (row, (speed, aims, stance, steps)) in [(4.7f32, false, 0usize, 8u32), (4.7, false, 0, 47), (2.2, true, 0, 40), (0.0, true, 0, 10), (1.6, true, 1, 40)].into_iter().enumerate() {
                for k in 0..8 {
                    let mut b = seen_going(k as f32 * std::f32::consts::FRAC_PI_4, speed, aims, steps, stance);
                    let (x, z) = (b.fighters[1].x, b.fighters[1].z);
                    // Standing still he is seen from eight sides.
                    let from = if speed > 0.0 { 0.55f32 } else { k as f32 * std::f32::consts::FRAC_PI_4 };
                    b.stand(0, (x + 3.1 * from.sin(), z + 3.1 * from.cos()), 0);
                    (b.fighters[0].yaw, b.fighters[0].pitch, b.fighters[0].armed) = (from + std::f32::consts::PI, -0.16, false);
                    b.fighters[0].stays_put();
                    b.aiming = false;
                    let f = b.frame();
                    std::fs::write(std::path::Path::new(&folder).join(format!("go{row}_{k}.ppm")), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb.clone()].concat()).unwrap();
                }
            }
        }
        let still = pose(&seen_going(0.0, 0.0, false, 20, 0));
        for k in 0..8 {
            let way = k as f32 * std::f32::consts::FRAC_PI_4;
            let (begins, runs) = (pose(&seen_going(way, 4.7, false, 8, 0)), pose(&seen_going(way, 4.7, false, 50, 0)));
            let (wx, wz) = way.sin_cos();
            // The hips lag behind the head towards where he goes: more as he sets out than when he is at his speed.
            let lag = |p: &super::super::figure::people::Pose| -((p.hips[0] - p.neck()[0]) * wx + (p.hips[2] - p.neck()[2]) * wz);
            assert!(lag(&begins) > lag(&still) + 0.05 && lag(&begins) > lag(&runs) && lag(&runs) > lag(&still) - 0.05, "{k}: {:.2} {:.2} {:.2}", lag(&still), lag(&begins), lag(&runs));
            for p in [&begins, &runs] {
                assert!((p.head_at()[0] - still.head_at()[0]).hypot(p.head_at()[2] - still.head_at()[2]) < 0.09, "{k}: his head has left its place");
            }
        }
        // To a side at a run his hips are turned there, and his rifle looks where he does.
        let side = pose(&seen_going(std::f32::consts::FRAC_PI_2, 4.7, false, 50, 0));
        let turned = (-side.across[0][2]).atan2(side.across[0][0]);
        assert!(turned > 0.55 && side.gun.unwrap().1[2] > 0.8, "{turned} {:?}", side.gun);
    }
}
