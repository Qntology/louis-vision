//! The drone looks into a room before anybody goes. He who has it stands along the wall, out of sight of the door, with the box in his hands; the drone goes
//! round the edge of the open door, hangs a little way in, turns once all round, goes deeper and turns again. Whoever it shows is remembered with his place
//! and said over the radio. Then the box goes away and the rifle comes up, and only then somebody goes in. Shot down, out of battery or torn, it goes on
//! without it.
//!
//! The player reckons where its drone is by what its own hand did, as it reckons its own steps: the keys carry the point that the camera looks at, the mouse
//! turns it about that point. Whom the camera sees comes by one of two ways, never by both: in a diagnosis it is told ([`told_from_above`]); else the eye is
//! asked ([`super::super::senses::Senses::look_from_above`]), which answers nothing until one is taught for such pictures, and where its answer lies on the
//! ground is reckoned by the flight ([`Flight::on_the_ground`]). How long and how far everything is, is assumed.

use super::super::drone::{CARRIED, FAST, HANDS_FULL, KEY, SLOWEST_AS_FROM};
use super::super::drone_signs::read_box;
use super::super::squad::{RoomState, Word};
use super::super::{FRAME_H, FRAME_W};
use super::rooms_in::{away, Stage, P};
use super::*;

/// So far along the wall from the door he stands who flies it.
pub(super) const STANDS_M: f32 = 3.4;
/// How far from the point the camera hangs in a room, and how far over the floor the point is.
const NEAR_M: f32 = 1.05;
/// Steps the drone is behind the hand.
const LATE: u32 = 20;
/// Once round in so many steps.
const ROUND: u32 = 66;
/// How high over the floor the point is that the camera looks at (drone.rs), and the middle of somebody who stands.
const POINT_M: f32 = 1.2;
const MIDDLE_M: f32 = 0.95;
/// Flatter than this under level a look says nothing of how far off somebody stands, and farther than this it is not believed.
const FLAT: f32 = 0.06;
const BELIEVED_M: f32 = 30.0;
/// It looks no longer than this.
const LASTS: u64 = 14 * STEPS_PER_S as u64;

/// Where its drone is meant to be.
#[derive(Clone, Copy, Debug)]
pub(super) struct Flight {
    since: u64,
    about: P,
    round: f32,
    far: f32,
    steep: f32,
    /// Which of the places it goes to is next, and how far round it has turned there.
    place: usize,
    turned: f32,
    settles: u32,
    missed: u32,
    /// The box goes away.
    ends: bool,
}

impl Flight {
    /// Where somebody stands whom the eye has there in the straight picture of the drone.
    fn on_the_ground(&self, s: &Sight) -> Option<P> {
        let (x, y) = (FRAME_W as f32 / 2.0 + 512.0 * s.right.tan(), FRAME_H as f32 / 2.0 - 512.0 * s.up.tan() / s.right.cos());
        let (right, up) = super::super::bodycam_eyes::turn_in_the_air(x, y, -self.steep);
        let ((s, c), flat) = (self.round.sin_cos(), self.far * self.steep.cos());
        let high = POINT_M + self.far * self.steep.sin() - MIDDLE_M;
        let far = high / (-up).tan();
        let (ws, wc) = (self.round + right).sin_cos();
        (up < -FLAT && high > 0.0 && far < BELIEVED_M).then(|| [self.about[0] - s * flat + ws * far, self.about[1] - c * flat + wc * far])
    }
}

/// Diagnosis only: whom the camera of his drone shows, from where he himself stands: in its picture, with neither walls nor smoke nor leaves between, and light
/// enough for its kind. And he has to have eyes for that picture just now.
pub fn told_from_above(game: &Battle) -> Option<Vec<P>> {
    let d = game.sees_from_above()?;
    if !game.sees_his_screen() {
        return Some(Vec::new());
    }
    let me = game.player();
    let thin = if d.camera == super::super::night_sights::THERMAL { super::super::night_sights::SMOKE_HIDES } else { 1.0 };
    let clear = |at: [f32; 3]| super::super::senses::pixel_of(game, at).is_some() && !game.blocked(d.at, at) && !game.smoked_by(d.at, at, thin);
    let shows = |f: &super::super::world::Fighter| (f.x - d.at[0]).hypot(f.z - d.at[2]) < 30.0 && (d.camera > 0 || game.light_at(f.chest()) > 0.12) && (clear(f.chest()) || clear(f.eye())) && !game.in_the_green(d.at, f);
    Some(game.fighters.iter().enumerate().filter(|(i, f)| *i != game.me && f.alive && game.is_foe(game.me, *i) && shows(f)).map(|(_, f)| [f.x - me.x, f.z - me.z]).collect())
}

impl Survivor {
    /// It has one with battery enough by what the plate over its guns says.
    pub(super) fn has_a_drone(&self) -> bool {
        self.rooms.on && self.hands.pack.drone > 0 && !on_trial("no-drone")
    }

    /// The box is in its hands: nothing it presses moves its feet or its head.
    pub(super) fn flies_now(&self) -> bool {
        self.rooms.flight.is_some()
    }

    /// What is before its eyes now is the picture of its drone, or may be: that says nothing of what lies about itself. When the box goes away only the picture
    /// counts.
    pub(super) fn looks_from_above(&self, frame: &GameFrame) -> bool {
        self.rooms.flight.is_some_and(|f| !f.ends) || self.glances_now() || self.holds_the_box() || read_box(frame).is_some()
    }

    pub(super) fn sends_the_drone(&mut self, yaw: f32) -> Vec<StepInput> {
        self.rooms.did.flown += 1;
        self.rooms.scouted = true;
        self.says_how_far(RoomState::Looks);
        self.rooms.flight = Some(Flight { since: self.now, about: self.behind.stands_at(), round: yaw, far: 9.0, steep: 0.6, place: 0, turned: 0.0, settles: 0, missed: 0, ends: false });
        vec![StepInput::hold(&[KEY], 1), StepInput::wait(HANDS_FULL)]
    }

    /// While it flies: on to the next place, round there, and home.
    pub(super) fn flies_on(&mut self, frame: &GameFrame, signs: &Signs) -> Option<Vec<StepInput>> {
        let mut f = self.rooms.flight?;
        let (from_above, eye) = (self.rooms.from_above.take(), self.rooms.eye_above.take());
        self.meant = 0.0;
        if f.ends || self.rooms.task.is_none() {
            self.lands();
            return None;
        }
        // The plate of the box is there as long as there is a picture from it.
        f.missed = if read_box(frame).is_some() { 0 } else { f.missed + 1 };
        if f.missed > 2 {
            self.lands();
            self.says_how_far(RoomState::Ready);
            return Some(vec![StepInput::wait(HANDS_FULL)]);
        }
        if f.missed > 0 {
            // Misread, shot down, or never in the air: without the box the same keys and the same mouse would turn and move itself.
            self.rooms.flight = Some(f);
            return Some(vec![StepInput::wait(5)]);
        }
        self.says_it_again();
        let at = self.behind.stands_at();
        let told = from_above.into_iter().flatten().map(|p| [at[0] + p[0], at[1] + p[1]]);
        let seen = eye.iter().flat_map(|l| &l.sights).filter(|s| s.kind == SightKind::Person).filter_map(|s| f.on_the_ground(s));
        // Itself and its own it knows by where they stand.
        let own: Vec<P> = self.mates_about().iter().map(|m| m.2).chain([at]).collect();
        let all: Vec<P> = told.chain(seen.filter(|p| own.iter().all(|o| away(*o, *p) > 1.5))).collect();
        self.sees_from_above(all);
        let gap = self.rooms.task?.gap;
        // Before the door, a little way in, and in the middle of the room.
        let places = [(1.5, 0.0), (-1.9, 0.0), (-4.6, 0.0)];
        let over = signs.hurt || self.now > f.since + LASTS || f.place >= places.len();
        if over {
            f.ends = true;
            self.rooms.flight = Some(f);
            self.says_how_far(RoomState::Ready);
            return Some(vec![StepInput::hold(&[KEY], 1), StepInput::wait(HANDS_FULL)]);
        }
        // Its eye comes in first and looks in: the point lies before it.
        let inward = gap.out + PI;
        let (out, along) = places[f.place];
        let to = gap.place(out - if f.place == 0 { NEAR_M } else { 0.0 }, along);
        // The point goes so far over the ground in a step, as the box flies it (drone.rs).
        let carries = (CARRIED * f.far.max(SLOWEST_AS_FROM)).min(FAST) / STEPS_PER_S as f32;
        let mut act: Vec<StepInput> = Vec::new();
        let off = turn_between(f.round, inward);
        if f.place == 0 && (off.abs() > 0.1 || f.far > NEAR_M * 1.1 || f.steep > 0.2) {
            // Near to the point, level, and with the way in before it.
            let n = 8u32;
            let (dx, dy) = ((off / n as f32 / RAD_PER_COUNT).round() as i32, ((0.16 - f.steep) / n as f32 / RAD_PER_COUNT).round() as i32);
            act.push(StepInput { dx, dy, scroll: i32::from(f.far > NEAR_M * 1.1), repeat: Repeat(n), ..Default::default() });
            f.round += dx as f32 * n as f32 * RAD_PER_COUNT;
            f.steep = (f.steep + dy as f32 * n as f32 * RAD_PER_COUNT).max(0.09);
            if f.far > NEAR_M * 1.1 {
                f.far = (f.far / 1.08f32.powi(n as i32)).max(1.0);
            }
        } else if away(f.about, to) > carries * 0.8 {
            // The keys carry the point by where the camera looks: one of eight ways each time.
            const WAYS8: [&[&str]; 8] = [&["w"], &["w", "d"], &["d"], &["s", "d"], &["s"], &["s", "a"], &["a"], &["w", "a"]];
            let way = super::rooms_in::way(f.about, to);
            let k = (turn_between(f.round, way) / (PI / 4.0)).round() as i32;
            let heading = f.round + k as f32 * PI / 4.0;
            let n = ((away(f.about, to) * turn_between(heading, way).cos() / carries).round() as u32).clamp(1, 10);
            act.push(StepInput::hold(WAYS8[k.rem_euclid(8) as usize], n));
            f.about = [f.about[0] + heading.sin() * carries * n as f32, f.about[1] + heading.cos() * carries * n as f32];
            f.settles = 0;
        } else if f.settles < LATE {
            act.push(StepInput::wait(5));
            f.settles += 5;
        } else if f.place > 0 && f.turned < TAU {
            let dx = (TAU / ROUND as f32 / RAD_PER_COUNT).round() as i32;
            act.push(StepInput { dx, repeat: Repeat(5), ..Default::default() });
            (f.round, f.turned) = (f.round + 5.0 * dx as f32 * RAD_PER_COUNT, f.turned + 5.0 * dx as f32 * RAD_PER_COUNT);
        } else {
            (f.place, f.turned, f.settles) = (f.place + 1, 0.0, 0);
            act.push(StepInput::wait(1));
        }
        self.rooms.flight = Some(f);
        Some(act)
    }

    /// It has its rifle again. What it does at the door begins now and not when the drone was sent: it still stands some metres along the wall.
    fn lands(&mut self) {
        self.rooms.flight = None;
        if let Some(t) = &mut self.rooms.task {
            t.stage_since = self.now;
        }
    }

    fn sees_from_above(&mut self, seen: Vec<P>) {
        let (at, me, now) = (self.behind.stands_at(), self.own_place(), self.now);
        for place in seen {
            let new = !self.rooms.him.iter().any(|h| away(h.0, place) < 1.0 && now < h.1 + 30);
            self.rooms.him.retain(|h| away(h.0, place) > 1.5);
            self.rooms.him.push((place, now));
            if let Some(o) = self.others.as_mut().filter(|_| new) {
                o.says_it(Word::There([place[0] - at[0] + me[0], place[1] - at[1] + me[1]]));
            }
        }
    }

    /// Alone with a drone it opens the door, goes back along the wall and looks in from there.
    pub(super) fn goes_back_to_fly(&mut self, yaw: f32) -> Option<Vec<StepInput>> {
        let task = self.rooms.task?;
        let (at, to) = (self.behind.stands_at(), task.gap.place(0.6, task.side * (task.gap.half + STANDS_M)));
        if away(at, to) > 0.5 && self.now < task.stage_since + 75 {
            return Some(self.sidles(yaw, to, task.gap.out + PI / 2.0 * -task.side, false, 10, &[]));
        }
        self.now_does(if self.is_to_keep_out() { Stage::Keeps } else { Stage::Beside });
        Some(self.sends_the_drone(yaw))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::drone::LASTS;
    use super::super::super::senses::Numb;
    use super::super::super::world::Cloud;
    use super::super::super::BattleConfig;
    use super::super::rooms_in::Gap;
    use super::*;

    const DOOR: Gap = Gap { at: [0.0, 0.0], out: 0.0, half: 0.55, window: false, shut: false, seen: 0 };

    /// He flies, looking along z on a plain: his drone hangs some metres behind him, and a foe stands six metres before him.
    fn flies() -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, like: false, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green, b.air) = (true, true, None, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        for (i, z) in [(0, 200.0), (1, 206.0)] {
            b.stand(i, (200.0, z), 0);
            let f = &mut b.fighters[i];
            (f.armed, f.mag, f.spare, f.yaw) = (true, 30, 90, 0.0);
            f.stays_put();
        }
        b.fighters[1].mag = 0;
        (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (1, LASTS);
        b.takes_the_box(0);
        b.fighters[0].kit.change = 0;
        let (at, d) = (b.fighters[0].eye(), &mut b.drones[0]);
        (d.about, d.at, d.far, d.steep) = ([at[0], at[1], at[2] + 1.0], [at[0], at[1] + 2.0, at[2] - 5.0], 6.3, 0.32);
        b
    }

    /// The player of that match at his place beside a door, with the box in his hands.
    fn pilot(b: &Battle) -> Survivor {
        let mut p = Survivor::of(&b.config);
        (p.now, p.third, p.began_at, p.faces) = (300, false, Some([200.0, 200.0]), Some(0.0));
        p.sets_out_for(DOOR, false);
        p.now_does(Stage::Beside);
        p.behind.is_back_at(DOOR.place(0.6, 0.55 + STANDS_M));
        p.sends_the_drone(0.0);
        p
    }

    fn looks(p: &mut Survivor, b: &mut Battle, told: Told) {
        let frame = b.frame();
        p.meets(b, &mut Numb, &frame, &[], 0, told, false).unwrap();
    }

    #[test]
    fn what_the_drone_shows_is_not_what_lies_before_himself() {
        let mut b = flies();
        assert!(super::super::super::senses::people_shown(&b).len() == 2, "himself and the other");
        let mut p = pilot(&b);
        looks(&mut p, &mut b, Told { people: true, things: true, ways: true, sounds: false });
        // Nobody is on his chart, nothing about him is known to be empty, and he is in no fight.
        assert!(p.areas.worst(p.now).is_empty() && p.areas.empty(p.now).is_empty() && p.risk == Risk::Calm, "{:?} {:?}", p.areas.worst(p.now), p.risk);
        // By the one way there is he knows where the other stands.
        let at = p.behind.stands_at();
        assert!(p.rooms.him.len() == 1 && away(p.rooms.him[0].0, [at[0], at[1] + 6.0]) < 0.1, "{:?}", p.rooms.him);
    }

    /// An eye for pictures from above that is never wrong, and how often each eye was asked.
    #[derive(Default)]
    struct Taught {
        says: Vec<Sight>,
        chest: u32,
        above: u32,
    }

    impl Senses for Taught {
        fn name(&self) -> &str {
            "taught"
        }
        fn look_at_picture(&mut self, _: &GameFrame) -> Look {
            self.chest += 1;
            Look::default()
        }
        fn look_from_above(&mut self, _: &GameFrame) -> Look {
            self.above += 1;
            Look { sights: self.says.clone(), ..Look::default() }
        }
        fn listen_to_piece(&mut self, _: &[i16]) -> Vec<super::super::super::hearing::Noise> {
            Vec::new()
        }
    }

    #[test]
    fn what_an_eye_makes_of_the_drones_picture_goes_in_at_one_place() {
        use super::super::super::from_air::{point_of, AirCam};
        let mut b = flies();
        let ground = b.fighters[0].y;
        // It hangs where his reckoning has it: six metres from a point a metre before him.
        let (far, steep) = (6.0f32, 0.35f32);
        let d = &mut b.drones[0];
        (d.about, d.far, d.steep, d.round) = ([200.0, ground + POINT_M, 201.0], far, steep, 0.0);
        d.at = [200.0, ground + POINT_M + far * steep.sin(), 201.0 - far * steep.cos()];
        b.fighters[1].x += 1.2;
        let cam = AirCam { focal: 512.0, tilt: -steep, ..AirCam::of(&b).unwrap() };
        let (he, me) = (b.fighters[1].clone(), b.fighters[0].clone());
        let sight = |f: &super::super::super::world::Fighter| {
            let (x, y, _) = point_of(&cam, [f.x, f.y + MIDDLE_M, f.z]).unwrap();
            let (right, up) = super::super::super::senses::turn_by(x, y, 0.0, 512.0);
            Sight { kind: SightKind::Person, right, up }
        };
        let plays = |says: Vec<Sight>, told: Told| {
            let (mut b, mut p, mut eye) = (b.clone(), pilot(&b), Taught { says, ..Taught::default() });
            let at = p.behind.stands_at();
            let f = p.rooms.flight.as_mut().unwrap();
            (f.about, f.far, f.steep, f.round) = ([at[0], at[1] + 1.0], far, steep, 0.0);
            let frame = b.frame();
            p.meets(&mut b, &mut eye, &frame, &[], 0, told, false).unwrap();
            assert!(p.areas.worst(p.now).is_empty() && p.risk == Risk::Calm && eye.chest == 0);
            (p.rooms.him.iter().map(|h| [h.0[0] - at[0], h.0[1] - at[1]]).collect::<Vec<P>>(), eye.above)
        };
        let nothing = Told::default();
        // Himself he leaves out; the other is where he is.
        let (him, asked) = plays(vec![sight(&me), sight(&he)], nothing);
        assert!(asked == 1 && him.len() == 1 && away(him[0], [he.x - me.x, he.z - me.z]) < 0.3, "{him:?}");
        // Until somebody is taught nothing comes of it, whatever else is told; and who is told of people asks no eye.
        assert_eq!(plays(Vec::new(), Told { things: true, ways: true, sounds: true, ..nothing }), (Vec::new(), 1));
        assert!(plays(vec![sight(&me)], Told { people: true, ..nothing }).1 == 0);
    }

    #[test]
    fn who_is_told_of_ways_alone_is_told_of_nobody_under_the_drone() {
        let mut b = flies();
        let mut p = pilot(&b);
        looks(&mut p, &mut b, Told { people: false, things: false, ways: true, sounds: false });
        assert!(p.flies_now() && p.rooms.him.is_empty() && p.rooms.from_above.is_none());
    }

    #[test]
    fn nobody_is_told_of_whom_the_picture_does_not_show() {
        let mut b = flies();
        assert!(told_from_above(&b).unwrap().len() == 1);
        // Smoke between them.
        let (a, c) = (b.drones[0].at, b.fighters[1].chest());
        b.clouds = vec![Cloud { at: [0, 1, 2].map(|k| a[k] + (c[k] - a[k]) * 0.6), age: 300 }];
        assert!(b.smoked(a, c) && told_from_above(&b).unwrap().is_empty());
        b.clouds.clear();
        // Right under a camera that looks level.
        b.drones[0].at = [c[0], c[1] + 6.0, c[2]];
        b.drones[0].about = [c[0], c[1] + 5.5, c[2] + 5.0];
        assert!(told_from_above(&b).unwrap().is_empty());
        assert!(super::super::super::senses::people_shown(&b).iter().all(|s| s.who != 1));
    }

    #[test]
    fn without_the_plate_of_the_box_he_touches_neither_keys_nor_mouse() {
        let mut b = flies();
        let mut p = pilot(&b);
        b.drones.clear();
        b.fighters[0].kit.pack.flies = false;
        let (frame, signs) = (b.frame(), Signs { mag: Some(30), heading: Some(0.0), health: 100.0, ..Signs::default() });
        for _ in 0..3 {
            p.now += 5;
            let act = p.flies_on(&frame, &signs).expect("he waits");
            assert!(act.iter().all(|s| s.keys.is_empty() && s.buttons.is_empty() && s.dx == 0 && s.dy == 0 && s.scroll == 0), "{act:?}");
        }
        assert!(!p.flies_now());
    }

    #[test]
    fn after_the_flight_he_goes_back_to_the_frame() {
        let mut b = flies();
        let mut p = pilot(&b);
        // A whole flight later the box goes away.
        p.now += 400;
        p.rooms.flight.as_mut().unwrap().ends = true;
        b.drones.clear();
        b.fighters[0].kit.pack.flies = false;
        let spot = p.beside(&p.rooms.task.unwrap());
        let before = away(p.behind.stands_at(), spot);
        assert!(before > 2.0);
        let signs = Signs { mag: Some(30), spare: 90, heading: Some(0.0), health: 100.0, ..Signs::default() };
        let (frame, mut yaw, mut nearest) = (b.frame(), 0.0, before);
        while p.rooms.task.is_some_and(|t| t.stage == Stage::Beside) && p.now < 800 {
            let act = p.goes_into_rooms(&frame, &Signs { heading: Some(yaw), ..signs.clone() }, &Look::default()).expect("it is at the door");
            p.behind.covers.goes_for_a_test(&act, yaw);
            nearest = nearest.min(away(p.behind.stands_at(), spot));
            yaw += heads(&act).last().copied().unwrap_or(0.0);
            p.now += 10;
        }
        assert!(nearest < 0.5, "{before} and then {nearest}");
        // And with something that blinds he takes one step out and throws, and does not go back and forth before the open door. But not under the eyes of him
        // who stands right behind it.
        let throws = |him: P| {
            let mut p = pilot(&b);
            p.rooms.flight = None;
            p.rooms.him.push((him, p.now));
            let signs = Signs { stuns: 1, ..signs };
            let mut yaw = 0.0;
            for k in 0..12 {
                let act = p.goes_into_rooms(&frame, &Signs { heading: Some(yaw), ..signs }, &Look::default()).expect("it is at the door");
                if p.rooms.did.stuns > 0 {
                    return Some((k, p.behind.stands_at()));
                }
                p.behind.covers.goes_for_a_test(&act, yaw);
                yaw += heads(&act).last().copied().unwrap_or(0.0);
                p.now += 10;
            }
            None
        };
        let (looks, from) = throws([2.5, -3.0]).expect("it throws");
        assert!(looks <= 5 && DOOR.of(from).1 < 1.2, "after {looks} looks from {from:?}");
        assert!(throws([0.0, -3.0]).is_none());
    }
}
