//! Leaning, with the closer look of the official rules: held `q` to the left, held `e` to the right. The feet stay where they are, the hips go a hand's
//! breadth aside and the trunk rolls over them, and with it the head, the eye, the rifle and what a round meets. So behind an edge only the head, a
//! shoulder and an arm show.
//!
//! Known: about 25 degrees, read off a film (docs/battleground_frames.md of the harness, chapter 4). Assumed: that the keys are held and not pressed
//! once, 0.2 s up and as long back, how far the hips go, and that the camera behind the shoulder goes with him to either side. The picture itself stays
//! level: it is painted in upright lines, and to turn it would mean to paint more than is shown and to paint it twice. Only the place the eye looks
//! from moves. Rounds begin at the eye, here as everywhere on this island: what stands before the leaning eye takes them.

use super::world::{ray_box, Battle, Block, Fighter, Solid, HEAD_H};
use super::{StepInput, STEPS_PER_S, STEP_S};

/// How far the trunk rolls, and how far the hips go aside.
pub const ROLL: f32 = 0.436;
pub const HIPS: f32 = 0.12;
/// Seconds from upright to all the way, and back.
const TAKES_S: f32 = 0.2;
/// How far the camera goes along to the side.
const CAMERA: f32 = 0.3;
/// So much room his head needs beside it.
const HEAD_M: f32 = 0.16;

/// Upright a place on his middle lies so `high`: how far aside and how high it comes to lie when he leans by `much` over hips so high.
fn leaned(much: f32, hips: f32, high: f32) -> [f32; 2] {
    let ((s, c), up) = ((much * ROLL).sin_cos(), high - hips);
    if up <= 0.0 { [HIPS * much * (high / hips).max(0.0), high] } else { [HIPS * much + up * s, hips + up * c] }
}

impl Fighter {
    /// How high the hips are he leans over.
    pub(super) fn hips(&self) -> f32 {
        0.93 - 0.48 * self.level().min(1.0)
    }

    /// How far he leans just now: who lies down brings his body back over his feet as he does, for his picture, his eye and what a round meets alike.
    pub(super) fn leaning(&self) -> f32 {
        if self.lean == 0.0 { 0.0 } else { self.lean * (3.0 - 2.0 * self.level()).clamp(0.0, 1.0) }
    }

    /// Where a place on his middle is that lies so high when he is upright.
    pub(super) fn on_him(&self, high: f32) -> [f32; 3] {
        let lean = self.leaning();
        if lean == 0.0 {
            return [self.x, self.y + high, self.z];
        }
        let ([aside, high], (s, c)) = (leaned(lean, self.hips(), high), self.yaw.sin_cos());
        [self.x + c * aside, self.y + high, self.z - s * aside]
    }

    /// The same of a place or a way that is known: as it would be if he stood upright. Said from his feet.
    pub(super) fn upright(&self, p: [f32; 3], d: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        let ((s, c), lean, hips) = (self.yaw.sin_cos(), self.leaning(), self.hips());
        let his = |v: [f32; 3]| [v[0] * c - v[2] * s, v[1], v[0] * s + v[2] * c];
        let back = |v: [f32; 3]| [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s];
        let (rs, rc) = (lean * ROLL).sin_cos();
        let rolled = |v: [f32; 3]| [v[0] * rc - v[1] * rs, v[0] * rs + v[1] * rc, v[2]];
        let q = his([p[0] - self.x, p[1] - self.y, p[2] - self.z]);
        let q = rolled([q[0] - HIPS * lean, q[1] - hips, q[2]]);
        (back([q[0], q[1] + hips, q[2]]), back(rolled(his(d))))
    }

    /// Where a round meets somebody who leans: legs, trunk and head, each a box of its own that is turned as he is.
    pub(super) fn meets_leaning(&self, o: [f32; 3], d: [f32; 3], tall: f32) -> (Option<f32>, Option<f32>) {
        let (s, c) = self.yaw.sin_cos();
        let his = |v: [f32; 3]| [v[0] * c - v[2] * s, v[1], v[0] * s + v[2] * c];
        let (from, way) = (his([o[0] - self.x, o[1] - self.y, o[2] - self.z]), his(d));
        let lean = self.leaning();
        let ((rs, rc), hips) = ((lean * ROLL).sin_cos(), self.hips());
        let rolled = |v: [f32; 3]| [v[0] * rc - v[1] * rs, v[0] * rs + v[1] * rc, v[2]];
        let (over, turned) = (rolled([from[0] - HIPS * lean, from[1] - hips, from[2]]), rolled(way));
        let part = |o: [f32; 3], d: [f32; 3], x: [f32; 2], y: [f32; 2], z: f32| ray_box(o, d, &Block { lo: [x[0], -z], hi: [x[1], z], y, solid: Solid::Wall });
        let middle = HIPS * lean * 0.5;
        let legs = part(from, way, [middle - 0.24, middle + 0.24], [0.0, hips], 0.28);
        let trunk = part(over, turned, [-0.27, 0.27], [-0.06, tall - HEAD_H - hips], 0.28);
        let head = part(over, turned, [-0.13, 0.13], [tall - HEAD_H - hips, tall - hips], 0.13);
        (head, match (legs, trunk) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) })
    }
}

impl Battle {
    /// Which way the keys lean him. Not lying, not in a sprint.
    pub(super) fn leaning_keys(&self, input: &StepInput, sprints: bool) -> f32 {
        if !self.config.leans || sprints { 0.0 } else { f32::from(input.has("e")) - f32::from(input.has("q")) }
    }

    /// One step towards it: to the right by `to` of all he can, as far as there is room for his head.
    pub(super) fn leans(&mut self, i: usize, to: f32) {
        let f = &self.fighters[i];
        if to == 0.0 && f.lean == 0.0 {
            return;
        }
        let free = f.stance < 2 && f.level() <= 1.0 && !f.swims && f.vault.is_none() && f.lands.is_none() && f.flies == 0 && f.boots.kick.is_none();
        let mut to = if free { to } else { 0.0 };
        if to != 0.0 {
            let (high, (s, c)) = (f.eye_high() - f.dips(), f.yaw.sin_cos());
            let far = leaned(1.0, f.hips(), high)[0];
            let room = self.first_for_feet([f.x, f.y + high, f.z], [c * to.signum(), 0.0, -s * to.signum()], far + HEAD_M);
            to *= ((room - HEAD_M) / far).clamp(0.0, 1.0);
        }
        let f = &mut self.fighters[i];
        let most = STEP_S / TAKES_S;
        f.lean += (to - f.lean).clamp(-most, most);
    }

    /// How far to the right of the upright eye the camera stands behind the shoulder.
    pub(super) fn camera_aside(&self) -> f32 {
        let l = self.fighters[self.me].leaning();
        0.3 + if l < 0.0 { (0.6 + CAMERA) * l } else { CAMERA * l }
    }

    /// The side to which a bot can lean out of the cover it stands at to look at a place: something stands close before it, and beside that it is open.
    pub(super) fn leans_out_to(&self, i: usize, at: [f32; 3]) -> Option<f32> {
        let f = &self.fighters[i];
        if !self.config.leans || f.stance == 2 || f.swims || !f.mind.level.knows_how() {
            return None;
        }
        let high = f.eye_high() - f.dips();
        let way = |o: [f32; 3]| { let d = [at[0] - o[0], at[1] - o[1], at[2] - o[2]]; let l = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.1); (d.map(|v| v / l), l) };
        let eye = [f.x, f.y + high, f.z];
        let (d, far) = way(eye);
        if far < 3.0 || self.first_solid(eye, d, 1.8) >= 1.8 {
            return None;
        }
        let (s, c) = way_there(f, at);
        let [aside, up] = leaned(1.0, f.hips(), high);
        // Who leans out already stays on that side: to change it would bring him back behind his cover each time he finds somebody.
        let first = if f.lean == 0.0 { f.mind.side() } else { f.lean.signum() };
        [first, -first].into_iter().find(|side| {
            let o = [f.x + c * aside * side, f.y + up, f.z - s * aside * side];
            let (d, far) = way(o);
            self.first_solid(eye, [c * side, 0.0, -s * side], aside + HEAD_M) > aside && self.first_solid(o, d, far) > far - 0.6
        })
    }
}

/// He looks there when he leans: sine and cosine of that way.
fn way_there(f: &Fighter, at: [f32; 3]) -> (f32, f32) {
    (at[0] - f.x).atan2(at[2] - f.z).sin_cos()
}

/// Steps from upright to all the way.
pub const STEPS: u32 = (TAKES_S * STEPS_PER_S as f32) as u32;

/// For whoever aims from behind an edge: how far aside and down the eye goes when he leans all the way, standing or crouched.
pub fn eye_goes(crouched: bool) -> [f32; 2] {
    let (hips, eye) = if crouched { (0.45, super::world::EYE[1]) } else { (0.93, super::world::EYE[0]) };
    let [aside, high] = leaned(1.0, hips, eye);
    [aside, eye - high]
}

#[cfg(test)]
mod tests {
    use super::super::world::{hits, heading};
    use super::super::{BattleConfig, Level, Repeat};
    use super::*;

    /// A post half a metre wide on a plain, the player close behind it and somebody twenty metres before it.
    fn post(config: BattleConfig) -> Battle {
        let mut b = Battle::new(5, BattleConfig { bots: 1, size_m: 300.0, like: false, bots_play: Level::High, ..config });
        b.sets_up(vec![Block { lo: [149.75, 151.0], hi: [150.25, 151.5], y: [-5.0, 60.0], solid: Solid::Trunk }]);
        b.set_down(150.0, 150.3, 0.0);
        b.goes_on = true;
        for (i, z, yaw) in [(0, 150.3, 0.0), (1, 171.0, std::f32::consts::PI)] {
            b.stand(i, (150.0, z), 0);
            let f = &mut b.fighters[i];
            (f.armed, f.mag, f.spare, f.yaw, f.goal) = (true, 30, 90, yaw, (150.0, z));
            f.stays_put();
        }
        b
    }

    fn holds(keys: &[&str], steps: u32) -> StepInput {
        StepInput { buttons: vec!["1".into()], ..StepInput::hold(keys, steps) }
    }

    #[test]
    fn the_eye_goes_aside_and_comes_back_and_the_feet_stay() {
        for (key, side) in [("e", 1.0), ("q", -1.0)] {
            for low in [false, true] {
                let mut b = post(BattleConfig::official_close());
                b.fighters[1].alive = false;
                b.act_unseen(&[if low { StepInput::hold(&["c"], 1) } else { StepInput::wait(1) }, StepInput::wait(12)]).unwrap();
                let (feet, eye) = ((b.player().x, b.player().z), b.player().eye());
                b.act_unseen(&[holds(&[key], STEPS)]).unwrap();
                let me = b.player();
                let aside = (me.eye()[0] - eye[0]) * side;
                assert!((0.35..0.45).contains(&aside) && me.eye()[1] < eye[1] && (me.x, me.z) == feet, "{key} low {low}: {aside}");
                assert!((aside - eye_goes(low)[0]).abs() < 0.02 && (eye[1] - me.eye()[1] - eye_goes(low)[1]).abs() < 0.02);
                assert!((b.camera()[0] - eye[0]) * side > aside, "the camera looks past the same side");
                b.act_unseen(&[holds(&[], STEPS)]).unwrap();
                assert!(b.player().lean == 0.0 && b.player().eye() == eye);
                let leaned = b.truth().leaned_s;
                assert!(leaned > 0.05 && leaned < 1.0, "said to have leaned {leaned} s");
            }
        }
    }

    #[test]
    fn nobody_leans_lying_in_a_sprint_through_a_wall_or_by_older_rules() {
        let lean = |config: BattleConfig, first: StepInput, input: StepInput| {
            let mut b = post(config);
            b.fighters[1].alive = false;
            b.act_unseen(&[first, StepInput::wait(20), input]).unwrap();
            b.player().lean
        };
        let close = BattleConfig::official_close();
        assert!(lean(close, StepInput::wait(1), holds(&["e"], 10)) > 0.99 && lean(close, StepInput::wait(1), holds(&["s", "e"], 10)) > 0.99);
        assert_eq!(lean(close, StepInput::hold(&["z"], 1), holds(&["e"], 10)), 0.0);
        assert_eq!(lean(close, StepInput::hold(&["d"], 30), StepInput::hold(&["w", "LeftShift", "e"], 10)), 0.0);
        assert_eq!(lean(BattleConfig { leans: false, ..close }, StepInput::wait(1), holds(&["e"], 10)), 0.0);
        assert_eq!(lean(BattleConfig { official_screen: true, ..BattleConfig::official_like() }, StepInput::wait(1), holds(&["e"], 10)), 0.0);
        // Beside the post there is room for a part of it only.
        let mut b = post(close);
        b.stand(0, (149.2, 151.25), 0);
        b.fighters[1].alive = false;
        b.act_unseen(&[holds(&["e"], 10)]).unwrap();
        assert!((0.3..0.99).contains(&b.player().lean) && b.player().eye()[0] < 149.62, "{}", b.player().lean);
    }

    /// Lines from far before him: how many meet him before the post does, how low the lowest of them, and those at the head.
    fn shows(b: &Battle) -> (u32, f32, u32) {
        let me = b.player();
        let (mut n, mut low, mut heads) = (0, f32::INFINITY, 0);
        for (i, k) in (0..80).flat_map(|i| (0..60).map(move |k| (i, k))) {
            let (o, d) = ([149.0 + i as f32 * 0.025, me.y + 0.02 + k as f32 * 0.03, 165.0], [0.0, 0.0, -1.0]);
            if let Some((_, head)) = hits(o, d, me).filter(|h| b.first_solid(o, d, 30.0) > h.0) {
                (n, low, heads) = (n + 1, low.min(o[1] - me.y), heads + u32::from(head));
            }
        }
        (n, low, heads)
    }

    #[test]
    fn behind_an_edge_only_the_head_a_shoulder_and_an_arm_show() {
        let mut b = post(BattleConfig::official_close());
        b.fighters[1].alive = false;
        // Upright a hand's breadth of him stands out on both sides, but not his head.
        assert_eq!(shows(&b).2, 0);
        let mut open = b.clone();
        open.stand(0, (152.0, 150.3), 0);
        let whole = { let me = open.player().clone(); (0..80).flat_map(|i| (0..60).map(move |k| (i, k))).filter(|(i, k)| hits([151.0 + *i as f32 * 0.025, me.y + 0.02 + *k as f32 * 0.03, 165.0], [0.0, 0.0, -1.0], &me).is_some()).count() as f32 };
        b.act_unseen(&[holds(&["e"], STEPS)]).unwrap();
        let me = b.player().clone();
        let beside = (0..60).filter(|k| { let o = [150.32, me.y + 0.02 + *k as f32 * 0.03, 165.0]; hits(o, [0.0, 0.0, -1.0], &me).is_some() }).map(|k| k as f32 * 0.03).fold(f32::INFINITY, f32::min);
        let (n, _, heads) = shows(&b);
        assert!(heads > 20 && (n as f32) < 0.35 * whole, "{n} of {whole}, {heads} at the head");
        assert!(beside > 0.7, "beside the edge he begins at {beside} m");
        // Through the sights of the leaning eye the edge stands beside the cross and not before it.
        assert!(b.first_solid(me.eye(), heading(0.0, 0.0), 30.0) >= 30.0);
        assert!(b.first_solid([150.0, me.eye()[1], 150.3], heading(0.0, 0.0), 30.0) < 1.0);
    }

    #[test]
    fn a_round_of_who_leans_flies_past_the_edge_and_one_of_who_does_not_hits_it() {
        for (key, falls) in [("e", true), ("b", false)] {
            let mut b = post(BattleConfig { handling: false, ..BattleConfig::official_close() });
            b.fighters[1].armed = false;
            b.fighters[1].mind.level = Level::Old;
            b.third = false;
            // To the middle of him from where the eye will be.
            let yaw = -(if falls { eye_goes(false)[0] } else { 0.0 } / 20.7f32).atan();
            (b.fighters[0].yaw, b.fighters[0].pitch) = (yaw, -0.02);
            b.act_unseen(&[holds(&[key], STEPS), StepInput { keys: vec![key.into()], buttons: vec!["0".into(), "1".into()], repeat: Repeat(3), ..Default::default() }, StepInput::wait(6)]).unwrap();
            assert_eq!(b.fighters[1].health < 100.0, falls, "{key}: {}", b.fighters[1].health);
        }
    }

    #[test]
    fn who_lies_down_or_climbs_while_he_leans_comes_back_over_his_feet() {
        use super::super::figure::people::{somebody, Doing};
        let mut b = post(BattleConfig::official_close());
        b.fighters[1].alive = false;
        b.act_unseen(&[StepInput::hold(&["c"], 1), StepInput::wait(12), holds(&["e"], STEPS), holds(&["z", "e"], 1)]).unwrap();
        let mut was = b.player().eye();
        for _ in 0..10 {
            let f = b.player().clone();
            // Drawn where a round meets him, and no leap of the eye.
            if f.level() < 1.5 {
                let m = somebody(5, &f, 0, Doing::default(), [0.0; 2], 0.0);
                let high = f.y + f.tall() - f.dips() - 0.12;
                let across = |has: &dyn Fn([f32; 3], [f32; 3]) -> bool| { let v: Vec<f32> = (0..200).map(|i| f.x - 1.0 + i as f32 * 0.01).filter(|x| has([*x, high, f.z + 8.0], [0.0, 0.0, -1.0])).collect(); v.iter().sum::<f32>() / v.len().max(1) as f32 };
                let (met, drawn) = (across(&|o, d| hits(o, d, &f).is_some()), across(&|o, d| m.first(o, d).is_some()));
                assert!((met - drawn).abs() < 0.14, "level {}: met at {met}, drawn at {drawn}", f.level());
            }
            b.act_unseen(&[StepInput::wait(1)]).unwrap();
            let eye = b.player().eye();
            assert!((eye[0] - was[0]).abs() < 0.14, "{was:?} {eye:?}");
            was = eye;
        }
        // One of the others begins to climb while he leans.
        let mut b = post(BattleConfig::official_close());
        let f = &mut b.fighters[1];
        (f.lean, f.vault) = (0.6, Some(super::super::moves::Vault { to: (f.x, f.z), left: 9, over: None }));
        b.act_unseen(&[StepInput::wait(5)]).unwrap();
        assert!(b.fighters[1].vault.is_some() && b.fighters[1].lean.abs() < 1e-6, "{}", b.fighters[1].lean);
    }

    #[test]
    fn who_leans_out_and_finds_somebody_stays_on_that_side() {
        let mut b = post(BattleConfig::official_close());
        b.stand(1, (150.0, 152.2), 0);
        b.stand(0, (150.0, 128.0), 0);
        let at = b.fighters[0].chest();
        for lean in [0.7f32, -0.7] {
            b.fighters[1].lean = lean;
            for side in [1.0, -1.0] {
                b.fighters[1].mind.tries(side);
                assert_eq!(b.leans_out_to(1, at), Some(lean.signum()));
            }
        }
        b.fighters[1].lean = 0.0;
        assert_ne!(b.leans_out_to(1, at), { b.fighters[1].mind.tries(1.0); b.leans_out_to(1, at) });
    }

    #[test]
    fn a_figure_that_leans_is_drawn_where_a_round_meets_it() {
        use super::super::figure::people::{somebody, Doing};
        let mut b = post(BattleConfig::official_close());
        b.act_unseen(&[holds(&["e"], STEPS)]).unwrap();
        for low in [false, true] {
            let filled = |lean: f32| {
                let mut f = b.player().clone();
                f.lean = lean;
                if low {
                    (f.stance, f.legs) = (1, Default::default());
                }
                let m = somebody(5, &f, 0, Doing { raised: 1.0, ..Doing::default() }, [0.0; 2], 0.0);
                let (mut met, mut drawn, mut heads, mut head_drawn) = (0, 0, 0, 0);
                for (i, k) in (0..100).flat_map(|i| (0..90).map(move |k| (i, k))) {
                    let (o, d) = ([f.x - 1.0 + i as f32 * 0.02, f.y + 0.01 + k as f32 * 0.02, f.z + 8.0], [0.0, 0.0, -1.0]);
                    let Some((_, head)) = hits(o, d, &f) else { continue };
                    let there = m.first(o, d).is_some();
                    (met, drawn) = (met + 1, drawn + u32::from(there));
                    if head {
                        (heads, head_drawn) = (heads + 1, head_drawn + u32::from(there));
                    }
                }
                [drawn as f32 / met as f32, head_drawn as f32 / heads as f32]
            };
            // About as well as when he stands upright.
            let (upright, leans) = (filled(0.0), filled(1.0));
            assert!(leans[0] > 0.9 * upright[0] && leans[1] > 0.9 * upright[1], "low {low}: {leans:?} and upright {upright:?}");
        }
    }

    #[test]
    fn a_bot_that_knows_how_leans_out_from_behind_its_post_and_an_old_one_never() {
        for (level, does) in [(Level::High, true), (Level::Middle, true), (Level::Low, false)] {
            let mut b = post(BattleConfig { bots_play: level, ..BattleConfig::official_close() });
            // Now it stands behind the post, and knows of the player in the open.
            b.stand(1, (150.0, 152.2), 0);
            b.stand(0, (150.0, 128.0), 0);
            let me = (150.0, 128.0);
            b.fighters[1].mind.level = level;
            b.fighters[1].mind.known = Some(super::super::bots::Known { who: 0, at: me, step: 0, seen: false });
            b.fighters[0].health = 1e6;
            let (mut most, mut fired) = (0.0f32, false);
            for _ in 0..90 {
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
                most = most.max(b.fighters[1].lean.abs());
                fired |= b.fighters[1].mag < 30 && b.fighters[1].lean.abs() > 0.5;
            }
            assert_eq!((most > 0.9, fired), (does, does), "{level:?}: {most}");
        }
    }
}
