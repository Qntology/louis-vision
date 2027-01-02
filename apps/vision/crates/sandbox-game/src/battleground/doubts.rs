//! Somebody or a door? What the second look is not sure of is neither shot at nor passed over: the player asks its ears, and stands still for a moment to
//! see whether it moves. (The user's rule, 2026-12-31.)
//!
//! Of 322 bursts at somebody a sound was known at 135, of 602 at nobody at 26 (64 matches on our own island). That the eye saw the same thing twice told
//! nothing: a door is a door at the second look as well.
//!
//! **Its own steps must not be taken for his.** Whatever is near goes across the picture when the player steps aside, and a door would walk. So it is asked
//! only of two pictures between which the player did nothing at all, and the place has to change more than what is about it: grass in the wind and the grain
//! of a stream change everywhere. One who stands still is not found by it; of him only the eye and the ear can tell.

use super::super::{FRAME_H, FRAME_W};
use super::*;

/// Shot at so often without anything coming of it, it is looked at standing still; and seen so often without a stir it is a door, for so many steps.
const VAIN: u32 = 2;
const STIRLESS: u32 = 2;
const A_DOOR: u64 = 40 * STEPS_PER_S as u64;
/// The player's own back in a picture from behind his shoulder: points beside the middle and under the horizon. It is somebody, and nobody to shoot at.
const OWN: [f32; 3] = [-82.0, 8.0, 62.0];

/// As old as this a sound may be, so far beside the place, and so sure of its side. With three seconds and twice the angle the ear spoke for 324 places in
/// 32 matches and somebody was at 80 of them. The ear itself is off by a degree or two once it knows front from back (ear_drills.rs); the rest is for the
/// place of the camera behind the shoulder.
const HEARD_S: f32 = 1.5;
const BESIDE: f32 = 0.09;
const SURE: f32 = 0.6;
/// The ear is wrong by half of the distance often, by more than this seldom.
const OFF_BY: f32 = 2.5;
/// To tell front from back the head goes so far to one side and then to the other, and is held still there for so many steps: of 48 who shot 30 m off 40
/// were known to within seven degrees by a still head and all 48 by one that turned.
const ASIDE: f32 = 0.35;
const HARKS: u32 = 9;
/// The same thing, as seen from where it stands: so little beside it.
const SAME_DOOR: f32 = 0.04;
/// Steps it stands still between two pictures: somebody who walks goes 0.2 m in them.
const STILL: u32 = 5;
/// It does not stand still for the same place again before so many steps, and never oftener than this.
const AGAIN: u64 = 10 * STEPS_PER_S as u64;
const REST: u64 = 2 * STEPS_PER_S as u64;
/// Half the width and the height, in points, of the place and of what is about it.
const PLACE: [i32; 2] = [12, 20];
const ABOUT: [i32; 2] = [44, 44];
/// Asked by squares of so many points: he fills few of the place when he is far off.
const SQUARE: i32 = 8;
/// He moves if a square of the place changes by more than this and by so many times as much as nine of ten squares about it.
const CHANGES: f32 = 10.0;
const TIMES: f32 = 2.5;

#[derive(Clone, Debug, Default)]
pub(super) struct Doubts {
    /// The picture before the last act, if the player did nothing in it.
    before: Option<GameFrame>,
    /// Places it stood still for: the way in the world, and when.
    asked: Vec<(f32, u64)>,
    /// What did not stir while it stood still: the way in the world, how often, and when last.
    stirless: Vec<(f32, u32, u64)>,
    /// The way of the last burst, and how many went there in a row.
    shot: (f32, u32),
    /// Of whom it was not sure, how many the ear and how many the picture said to be somebody, and how often it stood still.
    pub did: [u32; 4],
    /// Heard ones where something stands of which the steps aside had told how far off it is: that, and how far off the ear has the sound.
    pub crossed: Vec<(Sight, f32, f32)>,
    /// How often it turned its head to both sides for one of them.
    pub harks: u32,
}

/// The most that a square of the place changed, and what nine of ten squares about it stay below.
fn changes(before: &GameFrame, now: &GameFrame, x: f32, y: f32) -> (f32, f32) {
    let (x, y) = (x as i32, y as i32);
    let of = |x: i32, y: i32| -> f32 {
        let all = (0..SQUARE * SQUARE).map(|i| ((x + i % SQUARE) as u32, (y + i / SQUARE) as u32)).map(|(x, y)| (before.pixel(x, y), now.pixel(x, y)));
        all.map(|(a, b)| (0..3).map(|c| u32::from(a[c].abs_diff(b[c]))).sum::<u32>()).sum::<u32>() as f32 / (3 * SQUARE * SQUARE) as f32
    };
    let (mut here, mut about) = (0f32, Vec::new());
    for dy in (-ABOUT[1]..ABOUT[1]).step_by(SQUARE as usize) {
        for dx in (-ABOUT[0]..ABOUT[0]).step_by(SQUARE as usize) {
            let (px, py) = (x + dx, y + dy);
            if px < 0 || py < 0 || px + SQUARE > now.width as i32 || py + SQUARE > now.height as i32 {
                continue;
            }
            let by = of(px, py);
            if (dx + SQUARE / 2).abs() <= PLACE[0] && (dy + SQUARE / 2).abs() <= PLACE[1] { here = here.max(by) } else { about.push(by) }
        }
    }
    if about.is_empty() {
        return (0.0, 0.0);
    }
    about.sort_by(f32::total_cmp);
    (here, about[about.len() * 9 / 10])
}

/// Whether what stands there moved while the player stood still.
pub(super) fn moved(before: &GameFrame, now: &GameFrame, x: f32, y: f32) -> bool {
    let (here, about) = changes(before, now, x, y);
    here > CHANGES && here > TIMES * about
}

impl Survivor {
    /// Whom the ear or his own steps give away is somebody; of the others nothing is said but that they are doubtful.
    pub(super) fn asks_ears_and_steps(&mut self, frame: &GameFrame, signs: &Signs, look: &mut Look) {
        let before = self.unsure.before.take();
        self.unsure.crossed.clear();
        let Some(yaw) = signs.heading.filter(|_| !signs.map_open) else { return look.maybe.clear() };
        let horizon = FRAME_H as f32 / 2.0 + self.focal * self.pitch.tan();
        let at = |s: &Sight, focal: f32| (FRAME_W as f32 / 2.0 + focal * s.right.tan(), FRAME_H as f32 / 2.0 - focal * s.up.tan() * (1.0 + (s.right.tan() * focal / super::super::view::focal()).powi(2)).sqrt());
        if self.third {
            let focal = self.focal;
            let own = |s: &Sight| { let (x, y) = at(s, focal); s.kind == SightKind::Person && (OWN[0]..OWN[1]).contains(&(x - FRAME_W as f32 / 2.0)) && y > horizon + OWN[2] };
            look.sights.retain(|s| !own(s));
            look.maybe.retain(|s| !own(s));
        }
        let sounds: Vec<(f32, f32)> = [NoiseKind::Shot, NoiseKind::Steps, NoiseKind::Reload].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < HEARD_S && b.metres < 90.0 && b.sure > SURE).map(|b| (b.at, b.metres)).collect();
        for s in std::mem::take(&mut look.maybe) {
            self.unsure.did[0] += 1;
            let (x, y) = at(&s, self.focal);
            // The ear and the depth of the picture check each other: what is seen there stands so far off, and the sound came from so far off.
            let stands = self.behind.stands_that_way(yaw + s.right, self.now);
            let mut heard = false;
            for (_, metres) in sounds.iter().filter(|b| turn_between(b.0, yaw + s.right).abs() < BESIDE) {
                let apart = stands.is_some_and(|there| metres / there > OFF_BY || there / metres > OFF_BY);
                if let Some(there) = stands {
                    self.unsure.crossed.push((s, there, *metres));
                }
                heard |= !(apart && on_trial("depth-checks-ear"));
            }
            let steps = before.as_ref().is_some_and(|b| moved(b, frame, x, y));
            self.unsure.did[1] += u32::from(heard);
            self.unsure.did[2] += u32::from(steps && !heard);
            if heard || steps { look.sights.push(s) } else { look.maybe.push(s) }
        }
        // Of whom it was sure: who stirs or is heard is somebody, and what has not stirred twice is none.
        // Whoever has just been hit has somebody before him after all.
        self.unsure.stirless.retain(|d| self.now < d.2 + A_DOOR && !signs.hurt);
        let focal = self.focal;
        let unsure = &mut self.unsure;
        let now = self.now;
        look.sights.retain(|s| {
            if s.kind != SightKind::Person {
                return true;
            }
            let (x, y) = at(s, focal);
            let way = yaw + s.right;
            let heard = sounds.iter().any(|b| turn_between(b.0, way).abs() < BESIDE);
            let known = unsure.stirless.iter().position(|d| turn_between(d.0, way).abs() < SAME_DOOR);
            if heard || before.as_ref().is_some_and(|b| moved(b, frame, x, y)) {
                known.map(|i| unsure.stirless.remove(i));
                return true;
            }
            if before.is_some() {
                match known {
                    Some(i) => (unsure.stirless[i].1, unsure.stirless[i].2) = (unsure.stirless[i].1 + 1, now),
                    None => unsure.stirless.push((way, 1, now)),
                }
            }
            known.is_none_or(|i| unsure.stirless[i].1 < STIRLESS)
        });
    }

    /// It has fired: where to, and how often there in a row.
    pub(super) fn fired_that_way(&mut self, way: f32) {
        let again = turn_between(self.unsure.shot.0, way).abs() < SAME_DOOR;
        self.unsure.shot = (way, if again { self.unsure.shot.1 + 1 } else { 1 });
    }

    /// Stands still for one it is not sure of, if nothing else presses.
    pub(super) fn stands_still_to_see(&mut self, signs: &Signs, look: &Look) -> Option<Vec<StepInput>> {
        let yaw = signs.heading?;
        // It fires and fires and nothing comes of it: is that somebody at all?
        let vain = |s: &&Sight| s.kind == SightKind::Person && self.unsure.shot.1 >= VAIN && turn_between(self.unsure.shot.0, yaw + s.right).abs() < SAME_DOOR;
        if !signs.hurt && !signs.map_open && self.hurt_at.is_none_or(|when| self.now > when + 90) && look.sights.iter().filter(|s| s.kind == SightKind::Person).count() == 1 && look.sights.iter().any(|s| vain(&s)) {
            self.unsure.shot.1 = 0;
            self.unsure.did[3] += 1;
            return Some(vec![StepInput::wait(STILL)]);
        }
        let presses = signs.mag.is_none() || signs.map_open || signs.aloft.is_some() || signs.speed.is_some() || signs.hurt || self.hurry || look.sights.iter().any(|s| s.kind == SightKind::Person);
        if presses || self.unsure.asked.last().is_some_and(|a| self.now < a.1 + REST) {
            return None;
        }
        self.unsure.asked.retain(|a| self.now < a.1 + AGAIN);
        let new = look.maybe.iter().map(|s| yaw + s.right).find(|at| self.unsure.asked.iter().all(|a| turn_between(a.0, *at).abs() > 0.05))?;
        self.unsure.asked.push((new, self.now));
        self.unsure.did[3] += 1;
        // Something sounds from there or from just as far behind: the head tells which, by going to both sides and back.
        let mirrored = |at: f32| yaw + PI - turn_between(yaw, at);
        let sounds = [NoiseKind::Shot, NoiseKind::Steps].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < HEARD_S && b.metres < 90.0);
        if !on_trial("holds-its-head") && sounds.into_iter().any(|b| b.sure <= SURE && [b.at, mirrored(b.at)].iter().any(|at| turn_between(*at, new).abs() < BESIDE)) {
            self.unsure.harks += 1;
            let mut act = Vec::new();
            for by in [ASIDE, -2.0 * ASIDE, ASIDE] {
                act.extend(turn(by, &[]));
                act.push(StepInput::wait(HARKS));
            }
            return Some(act);
        }
        Some(vec![StepInput::wait(STILL)])
    }

    /// After it decided: a picture is kept only if it is about to do nothing.
    pub(super) fn keeps_still_picture(&mut self, frame: &GameFrame, signs: &Signs, act: &[StepInput]) {
        let still = !signs.map_open && !self.looks_from_above(frame) && act.iter().all(|s| s.keys.is_empty() && s.buttons.is_empty() && s.dx == 0 && s.dy == 0);
        self.unsure.before = (still && act.iter().map(|s| s.repeat.0).sum::<u32>() >= 3).then(|| frame.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::senses::people_shown;
    use super::super::super::{BattleConfig, Level};
    use super::*;

    /// One of the island's houses before the player, `far` metres off, and a bot between them that stands there.
    fn before_a_house(seed: u64, far: f32, detailed: bool) -> Option<Battle> {
        let mut b = Battle::new(seed, BattleConfig { detailed, bots: 1, bots_play: Level::Low, streamed: true, ..BattleConfig::official_close() });
        b.air = None;
        let h = b.houses.get(seed as usize % b.houses.len().max(1))?.clone();
        let (x, z) = ((h.lo[0] + h.hi[0]) / 2.0, h.lo[1] - far - 3.0);
        if !b.free(x, z) || !b.free(x + 1.5, z + far) {
            return None;
        }
        b.set_down(x, z, 0.0);
        b.stand(1, (x + 1.5, z + far), 0);
        b.fighters[1].stays_put();
        b.fighters[1].armed = false;
        b.act_unseen(&[StepInput::wait(12)]).ok()?;
        Some(b)
    }

    #[test]
    fn who_walks_is_told_from_a_door_and_the_own_steps_from_his() {
        // Walking to the side at a walk's pace: he is found while the player stands still, and nothing else of the picture is taken for him.
        // And with more detail, where leaves stir in the wind, as well.
        for (far, detailed) in [(12.0f32, false), (30.0, false), (55.0, false), (12.0, true), (30.0, true), (55.0, true)] {
            let (mut walks, mut stands, mut wrong, mut places, mut asked) = (0, 0, 0, 0, 0);
            for seed in 5200..5214u64 {
                let Some(mut b) = before_a_house(seed, far, detailed) else { continue };
                let there = |b: &Battle| people_shown(b).first().map(|s| (s.x, s.y));
                if there(&b).is_none() {
                    continue;
                }
                asked += 1;
                let before = b.frame();
                b.act_unseen(&[StepInput::wait(STILL)]).unwrap();
                let still = b.frame();
                if let Some((x, y)) = there(&b) {
                    stands += u32::from(moved(&before, &still, x, y));
                }
                // A grid of places over the whole picture: walls, doors, trunks, grass.
                for (x, y) in (0..12).flat_map(|i| (0..5).map(move |j| (60.0 + i as f32 * 82.0, 190.0 + j as f32 * 60.0))) {
                    places += 1;
                    wrong += u32::from(moved(&before, &still, x, y));
                }
                b.fighters[1].x += STILL as f32 / STEPS_PER_S as f32 * 1.7;
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
                let after = b.frame();
                if let Some((x, y)) = there(&b) {
                    walks += u32::from(moved(&still, &after, x, y));
                }
            }
            println!("{far} m: of {asked} who walk {walks} found, of those who stand {stands}, of {places} places {wrong}");
            assert!(asked >= 5 && walks * 100 >= asked * 55 && wrong * 100 < places * 2);
        }
    }

    #[test]
    fn whom_it_is_not_sure_of_it_shoots_at_only_when_the_ear_says_so_and_else_it_stands_still_once() {
        use super::super::super::hearing::Noise;
        let mut p = Survivor::of(&BattleConfig::official_close());
        let frame = GameFrame { width: FRAME_W, height: FRAME_H, rgb: vec![90; (FRAME_W * FRAME_H * 3) as usize] };
        let signs = Signs { heading: Some(1.0), mag: Some(30), spare: 60, health: 100.0, ..Signs::default() };
        let there = |right: f32| Look { maybe: vec![Sight { kind: SightKind::Person, right, up: 0.0 }], ways: vec![9.0; WAYS], ..Look::default() };
        p.now = 400;
        let mut look = there(0.3);
        p.asks_ears_and_steps(&frame, &signs, &mut look);
        assert!(look.sights.is_empty() && look.maybe.len() == 1, "nothing speaks for him");
        assert_eq!(p.stands_still_to_see(&signs, &look), Some(vec![StepInput::wait(STILL)]));
        p.now += REST + 1;
        assert_eq!(p.stands_still_to_see(&signs, &look), None, "not again for the same door");
        assert!(p.stands_still_to_see(&Signs { hurt: true, ..signs.clone() }, &there(-0.4)).is_none(), "who is hit does not wait");
        // A sound that may as well come from behind: it turns to both sides and looks there again.
        let mut p = Survivor::of(&BattleConfig::official_close());
        p.now = 400;
        let either = |i: usize| if [0.3f32, PI - 0.3].iter().any(|a| turn_between(*a, super::super::super::hearing::middle_of(i)).abs() < 0.1) { 0.0 } else { -9.0 };
        p.sounds.add(&Noise { kind: NoiseKind::Steps, sure: 1.0, chances: std::array::from_fn(either), metres: 25.0, up: 0.0, tone: [0.0; super::super::super::hearing::TONES], on: [0.0; 12], within: 0.0 }, 1.0, 395);
        let mut look = there(0.3);
        p.asks_ears_and_steps(&frame, &signs, &mut look);
        assert!(look.sights.is_empty(), "it may be behind");
        let act = p.stands_still_to_see(&signs, &look).unwrap();
        let turns: Vec<f32> = heads(&act);
        assert!(turns.iter().copied().fold(0.0, f32::max) > 0.3 && turns.iter().copied().fold(0.0, f32::min) < -0.3 && turns.last().unwrap().abs() < 0.01 && p.unsure.harks == 1, "{act:?}");
        // Steps from there, and then from the other side.
        for (at, found) in [(0.3, true), (-0.9, false), (0.5, false)] {
            let mut p = Survivor::of(&BattleConfig::official_close());
            p.now = 400;
            p.sounds.add(&Noise::known(NoiseKind::Steps, at, 25.0), 1.0, 395);
            let mut look = there(0.3);
            p.asks_ears_and_steps(&frame, &signs, &mut look);
            assert_eq!(!look.sights.is_empty(), found, "a sound {at} aside");
        }
    }

    #[test]
    fn it_keeps_no_picture_from_before_a_step_of_its_own() {
        let mut p = Survivor::of(&BattleConfig::official_close());
        let (frame, signs) = (GameFrame { width: FRAME_W, height: FRAME_H, rgb: vec![0; (FRAME_W * FRAME_H * 3) as usize] }, Signs::default());
        for (act, kept) in [(StepInput::wait(5), true), (StepInput::wait(2), false), (StepInput::hold(&["d"], 5), false), (StepInput { dx: 3, ..StepInput::wait(5) }, false), (StepInput { buttons: vec!["0".into()], ..StepInput::wait(5) }, false)] {
            p.keeps_still_picture(&frame, &signs, &[act.clone()]);
            assert_eq!(p.unsure.before.is_some(), kept, "{act:?}");
        }
    }

    #[test]
    fn a_door_it_shot_at_in_vain_is_left_alone_and_who_is_heard_there_is_not() {
        use super::super::super::hearing::Noise;
        let frame = GameFrame { width: FRAME_W, height: FRAME_H, rgb: vec![90; (FRAME_W * FRAME_H * 3) as usize] };
        let signs = Signs { heading: Some(1.0), mag: Some(30), spare: 60, health: 100.0, ..Signs::default() };
        let door = || Look { sights: vec![Sight { kind: SightKind::Person, right: 0.2, up: 0.0 }], ways: vec![9.0; WAYS], ..Look::default() };
        for heard in [false, true] {
            let mut p = Survivor::of(&BattleConfig::official_close());
            p.now = 400;
            let mut waits = 0;
            for _ in 0..12 {
                p.now += 10;
                if heard {
                    let now = p.now;
                    p.sounds.add(&Noise::known(NoiseKind::Shot, 0.2, 25.0), 1.0, now);
                }
                let mut look = door();
                p.asks_ears_and_steps(&frame, &signs, &mut look);
                if look.sights.is_empty() {
                    break;
                }
                let act = p.stands_still_to_see(&signs, &look).unwrap_or_else(|| { p.fired_that_way(1.2); vec![StepInput { buttons: vec!["0".into()], ..StepInput::wait(9) }] });
                waits += u32::from(act[0].buttons.is_empty());
                p.keeps_still_picture(&frame, &signs, &act);
            }
            let mut look = door();
            p.now += 5;
            if heard {
                let now = p.now;
                p.sounds.add(&Noise::known(NoiseKind::Shot, 0.2, 25.0), 1.0, now);
            }
            p.asks_ears_and_steps(&frame, &signs, &mut look);
            assert_eq!((look.sights.is_empty(), waits >= STIRLESS), (!heard, true), "heard {heard}, stood still {waits} times");
        }
    }

    #[test]
    fn its_own_back_is_nobody_to_shoot_at() {
        // Behind the shoulder his back stands in the same place of every picture; the same place seen with the eye may be somebody.
        let signs = Signs { heading: Some(1.0), mag: Some(30), health: 100.0, ..Signs::default() };
        let frame = GameFrame { width: FRAME_W, height: FRAME_H, rgb: vec![90; (FRAME_W * FRAME_H * 3) as usize] };
        for third in [true, false] {
            let mut p = Survivor::of(&BattleConfig::official_close());
            p.third = third;
            let (right, up) = super::super::super::senses::turn_by(471.0, 422.0, 0.0, p.focal);
            let mut look = Look { sights: vec![Sight { kind: SightKind::Person, right, up }], ..Look::default() };
            p.asks_ears_and_steps(&frame, &signs, &mut look);
            assert_eq!(look.sights.is_empty(), third);
        }
    }

    #[test]
    fn whoever_plays_it_from_outside_gets_the_same_doubts() {
        // The way of the app and of the official game: a picture in, an act out. The rule was joined to the island's own way alone at first.
        struct Unsure;
        impl Senses for Unsure {
            fn name(&self) -> &str {
                "unsure"
            }
            fn look_at_picture(&mut self, _: &GameFrame) -> Look {
                Look { maybe: vec![Sight { kind: SightKind::Person, right: 0.3, up: 0.0 }], ways: vec![9.0; WAYS], ..Look::default() }
            }
            fn listen_to_piece(&mut self, _: &[i16]) -> Vec<super::super::super::hearing::Noise> {
                Vec::new()
            }
        }
        let mut b = (5200..5240).find_map(|seed| before_a_house(seed, 12.0, false)).unwrap();
        (b.fighters[0].armed, b.fighters[0].mag, b.fighters[0].spare) = (true, 30, 90);
        let mut p = Survivor::of(&b.config);
        let (mut frame, mut stood, mut gone, mut read) = (b.frame(), false, 0, Vec::new());
        for _ in 0..40 {
            let act = p.answer(&mut Unsure, &frame, &[], b.step, gone);
            let signs = super::super::super::player::read_signs(&frame);
            read.push((signs.map_open, signs.heading.is_some(), signs.mag));
            stood |= act == [StepInput::wait(STILL)] && p.unsure.did[3] > 0;
            gone = act.iter().map(|s| s.repeat.0 as usize).sum();
            b.act_unseen(&act).unwrap();
            frame = b.frame();
        }
        assert!(p.unsure.did[0] > 0 && stood, "asked about {:?}, read {read:?}", p.unsure.did);
    }
}
