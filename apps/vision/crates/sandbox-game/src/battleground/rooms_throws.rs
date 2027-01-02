//! Somebody in there waits with his rifle on the door. It has seen him as it leaned past the edge, or heard him, or it has seen all of the room but the corners beside
//! the door; and it does not go in to him: something comes in first, over the doorstep, off a wall, through a window or a storey higher (throw_plans.rs).

use super::super::throw_plans::{burns, Throw, What, SOFT};
use super::super::world::THROWN_IN;
use super::rooms_in::{away, way, Task, P};
use super::*;

/// Nearer to him than that it has to burst to be worth it.
const WORTH_FRAG_M: f32 = 4.5;
const WORTH_STUN_M: f32 = 5.0;
/// For so long it tries to get to the place for it.
const GETS_THERE: u64 = 75;

impl Survivor {
    /// The throw and the way to where it has to stand for it. `unseen`: it has looked into the room from every side of the door.
    pub(super) fn throws_by_a_plan(&mut self, signs: &Signs, yaw: f32, task: &Task, unseen: bool) -> Option<Vec<StepInput>> {
        if self.heard_behind(&task.gap).is_some() || self.him_behind(&task.gap).is_some() {
            self.rooms.heard_in = Some(self.now);
        }
        if signs.stuns + signs.grenades == 0 || !self.like || !self.real || task.leaves || task.gap.shut || self.a_mate_is_inside(&task.gap) || on_trial("throws-nothing") {
            return None;
        }
        let at = self.behind.stands_at();
        if let Some((t, what, since)) = self.rooms.throws {
            if self.now < since + GETS_THERE && away(t.from, at) > 0.3 {
                let mut act = self.sidles(yaw, t.from, t.yaw, false, 10, &[]);
                act.push(StepInput::wait(1));
                return Some(act);
            }
            self.rooms.throws = None;
            if away(t.from, at) < 0.6 {
                return Some(self.throws_and_goes_in(signs, yaw, t, what, task));
            }
            return None;
        }
        let gap = task.gap;
        let waits = self.near_the_frame(task);
        let place = super::super::throw_plans::Place { waits: Some([waits[0] - at[0], waits[1] - at[1]]), ..self.rooms.place.clone()? };
        // Here, beside the frame on its own side, and farther out; the other side of the door would be past his rifle.
        let spots = [(0.9f32, 0.35f32), (1.3, 0.5), (1.8, 0.9), (2.6, 1.3)].map(|(out, along)| gap.place(out, task.side * (gap.half + along)));
        let from: Vec<P> = std::iter::once(at).chain(spots).map(|p| [p[0] - at[0], p[1] - at[1]]).collect();
        let kinds: Vec<What> = [(signs.stuns > 0, What::Stun), (signs.grenades > 0, What::Frag)].into_iter().filter(|k| k.0).map(|k| k.1).collect();
        let he = self.him_behind(&task.gap).or_else(|| self.heard_behind(&task.gap));
        let near = kinds.iter().filter_map(|what| he.and_then(|him| place.throw_at(&from, [him[0] - at[0], place.floor, him[1] - at[1]], *what)).map(|t| (t, *what)));
        let best = near.filter(|(t, what)| !t.shows && t.misses < if *what == What::Stun { WORTH_STUN_M } else { WORTH_FRAG_M }).min_by(|a, b| a.0.misses.total_cmp(&b.0.misses));
        // Of one whom it only knows to be in there: over all that it has not seen from its side of the door.
        let knows = self.rooms.knows_of_him || self.rooms.heard_in.is_some_and(|t| self.now < t + 40 * u64::from(STEPS_PER_S));
        let over = || {
            if !knows || !(unseen || he.is_some()) {
                return None;
            }
            let arc: Vec<P> = if unseen { (1..9).map(|k| { let a = 0.22 * k as f32; let p = gap.place(0.1 + 1.2 * a.sin(), task.side * (gap.half + 1.2 * a.cos())); [p[0] - at[0], p[1] - at[1]] }).collect() } else { Vec::new() };
            let dark = place.unseen(&arc, 0);
            kinds.iter().filter_map(|what| place.throw_over(&from, &dark, *what).map(|(t, part)| (t, *what, part))).filter(|(_, what, part)| *part > if *what == What::Stun { 0.5 } else { 0.25 }).max_by(|a, b| a.2.total_cmp(&b.2)).map(|(t, what, _)| (t, what))
        };
        let (t, what) = best.or_else(over)?;
        let t = Throw { from: [t.from[0] + at[0], t.from[1] + at[1]], ..t };
        self.rooms.throws = Some((t, what, self.now));
        if away(t.from, at) < 0.3 {
            self.rooms.throws = None;
            return Some(self.throws_and_goes_in(signs, yaw, t, what, task));
        }
        Some(self.sidles(yaw, t.from, t.yaw, false, 10, &[]))
    }

    /// From its corner at him who is heard outside or a storey lower: through the door, a window or down the stairs, if it bursts where it does not harm itself.
    pub(super) fn throws_out(&mut self, signs: &Signs, yaw: f32, him: P) -> Option<Vec<StepInput>> {
        use super::super::rooms::STOREY;
        let (at, place) = (self.behind.stands_at(), self.rooms.place.as_ref()?);
        let him = [him[0] - at[0], him[1] - at[1]];
        let inside = (place.lo[0]..place.hi[0]).contains(&him[0]) && (place.lo[1]..place.hi[1]).contains(&him[1]);
        // On its own floor and in the room with it he is the rifle's business.
        let low = if inside && place.floor < -1.0 { -STOREY } else if inside { return None } else { place.floor - 0.1 };
        let t = place.throw_at(&[[0.0; 2]], [him[0], low, him[1]], What::Frag).filter(|t| t.misses < 3.0 && !t.shows)?;
        let own = t.bursts[0].hypot(t.bursts[2]);
        if place.clear(t.bursts, [0.0, 1.0, 0.0]) && own < 9.0 {
            return None;
        }
        Some(self.lets_it_fly(signs, yaw, t, What::Frag, None))
    }

    /// Up through the hole over the stairs, from where it stands beside their foot: at the place where he was heard, or at the head of the stairs, where whoever holds
    /// the floor above has his rifle. Then up, as soon as it has burst.
    pub(super) fn throws_up(&mut self, signs: &Signs, yaw: f32, (foot, head): (P, P), side: f32) -> Option<Vec<StepInput>> {
        use super::super::rooms::STOREY;
        let (at, place) = (self.behind.stands_at(), self.rooms.place.as_ref()?);
        let up = way(foot, head);
        let heard = [NoiseKind::Steps, NoiseKind::Reload, NoiseKind::Shot].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 8.0 && b.metres < 16.0).min_by(|a, b| a.age.total_cmp(&b.age)).map(|b| [b.at.sin() * b.metres, b.at.cos() * b.metres]);
        let about = [1.0f32, 2.5].map(|m| [head[0] - at[0] + up.cos() * side * m, head[1] - at[1] - up.sin() * side * m]);
        let what = if signs.stuns > 0 { What::Stun } else { What::Frag };
        let worth = if what == What::Stun { WORTH_STUN_M } else { WORTH_FRAG_M };
        let t = heard.into_iter().chain(about).filter_map(|him| place.throw_at(&[[0.0; 2]], [him[0], place.floor + STOREY, him[1]], what)).find(|t| t.storey == 1 && t.misses < worth && !t.shows)?;
        let act = self.lets_it_fly(signs, yaw, t, what, None);
        let held = act.iter().fold((0, 0), |(go, held), s| { let go = go + s.repeat.0; (go, if s.presses("0") { go } else { held }) }).1;
        self.rooms.climbs_at = Some(self.now + u64::from(self.thinks + held + THROWN_IN + t.flight) + 1);
        Some(act)
    }

    /// The throw, and the moment to go in with it: when it bursts, and to the side where he was.
    fn throws_and_goes_in(&mut self, signs: &Signs, yaw: f32, t: Throw, what: What, task: &Task) -> Vec<StepInput> {
        let follows = !on_trial("does-not-follow-it");
        let mut act = self.lets_it_fly(signs, yaw, t, what, (!follows).then(|| self.beside(task)));
        let mut held = 0;
        let mut go = 0;
        for s in &act {
            go += s.repeat.0;
            if s.presses("0") {
                held = go;
            }
        }
        if follows {
            // To the side where he was seen or heard, or else to the one that it has not looked into: its own.
            let side = self.rooms.him.iter().filter(|h| self.now < h.1 + 90).map(|h| h.0).next_back().or_else(|| self.heard_behind(&task.gap)).map(|p| task.gap.of(p).1).filter(|a| a.abs() > 0.4).map_or(task.side, f32::signum);
            self.rooms.goes_at = Some((self.now + u64::from(self.thinks + held + THROWN_IN + t.flight) + 1, side));
            // And from where it threw straight to the frame.
            act.extend(self.sidles(t.yaw, self.near_the_frame(task), task.gap.out + std::f32::consts::PI, false, 8, &[]));
        }
        act
    }

    /// Out of the hand as it was planned, and then back to where it is hidden with the eyes off it.
    pub(super) fn lets_it_fly(&mut self, signs: &Signs, yaw: f32, t: Throw, what: What, back_to: Option<P>) -> Vec<StepInput> {
        self.holds = [signs.grenades > 0, signs.smokes > 0, signs.stuns > 0];
        let did = &mut self.rooms.did;
        (did.stuns, did.planned, did.off_walls, did.storeys) = (did.stuns + 1, did.planned + 1, did.off_walls + u32::from(t.walls > 0), did.storeys + u32::from(t.storey > 0));
        if std::env::var_os("BATTLE_MATES").is_some() {
            eprintln!("[BATTLE PLANS] t{} {what:?} {t:?}", self.now);
        }
        let holds = |keys: &[&str], steps: u32| StepInput { buttons: vec!["0".into()], ..StepInput::hold(keys, steps) };
        let mut act = Vec::new();
        self.stand(&mut act);
        act.extend(self.aim(turn_between(yaw, t.yaw), t.pitch - self.pitch));
        for _ in 0..self.presses_for(if what == What::Stun { "8" } else { "5" }) {
            act.extend(press("5", 3));
        }
        act.push(StepInput::wait(8));
        let low: &[&str] = if t.soft { &["LeftControl"] } else { &[] };
        act.push(holds(&[], 3));
        if what == What::Frag {
            act.push(holds(&["r"], 1));
        }
        let mut left = burns(what, t.flight);
        while left > 0 {
            act.push(holds(&[], left.min(40)));
            left -= left.min(40);
        }
        debug_assert!((0.4..0.6).contains(&SOFT));
        act.push(holds(low, 1));
        act.push(StepInput::hold(low, THROWN_IN + 1));
        act.extend(press("1", 2));
        act.extend(self.aim(0.0, -self.pitch));
        if let Some(p) = back_to {
            let back = way(t.from, p);
            act.extend(turn(turn_between(t.yaw, back), &["w"]));
            act.push(StepInput::hold(&["w"], 5));
        }
        self.meant = 0.0;
        act
    }
}
