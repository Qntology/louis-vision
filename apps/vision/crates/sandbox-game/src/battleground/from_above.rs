//! What the player does with a drone, and with what it has shown him. He takes the box when nobody is upon him and there is a reason: a shot from somebody he
//! does not see, or open ground to cross. The drone goes up before him towards what he wants to know, sideways for a moment so that its two pictures lie apart
//! and give depth, and is sent home as soon as he knows enough or somebody comes near: while he holds the box he holds no rifle.
//!
//! What he knows then is a map with what stands there (map_from_above.rs) and who is where. By it he goes round so that what stands between stays between,
//! turns to where the other one will come into sight, throws over what hides him, fires by the true distance, and tells the others. He believes a place for
//! some seconds only: who was seen from above has not stopped walking.
//!
//! The island is asked for three things and no more: the pictures of the two cameras, where the drone is from where it took off, and, as long as he is told
//! who is to be seen, who is in those pictures. Everything else here comes out of them. All times and limits are assumed until the drills say otherwise.

use super::super::crossed_views::{self, Ray, Regard};
use super::super::drone::HANDS_FULL;
use super::super::drone_depth::{by_a_ruler, by_flight, by_twins, flown, TWINS_M};
use super::super::from_air::{picture, AirCam};
use super::super::map_from_above::{far, CHEST, follows, whom_it_sees, Above, Somebody, What, P};
use super::*;

/// By what the drone knows how far anything is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Eyes {
    /// The pictures of its two cameras, matched.
    #[default]
    Pictures,
    /// The truth with errors as large as were measured: for drills that are to go fast.
    Ruler,
    /// It does not. Who is seen stands where the line of sight meets a plane.
    None,
}

/// Which rules he flies by, for the drills: of these one is kept, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rules {
    /// He takes the box for every reason, wherever he stands.
    Anywhere,
    /// Only from behind something that stops rounds, home as soon as nobody shows, and then round him who stays.
    #[default]
    Hidden,
    /// The same, and what he saw says only where to aim from there: he never goes round.
    Stays,
}

/// Seconds in the air at most, and what is enough to know of somebody: how often seen, and how well.
const LONGEST_S: f32 = 8.0;
const ENOUGH_LOOKS: u32 = 2;
const ENOUGH_M: f32 = 2.5;
const ENOUGH_M_S: f32 = 1.5;
/// By the better rules he is down again by then if nobody has shown himself: a flight that shows nobody was worse than none.
const NOBODY_S: f32 = 3.6;
/// Nobody seen by then: it goes nearer and looks down steeper, behind what may hide him.
const NEARER_S: f32 = 3.5;
/// How steep the camera looks down on its point, and from how far; and how far before him that point is led.
const STEEP: f32 = 0.65;
const OFF_M: f32 = 26.0;
/// From over his own head it sees and measures so far: two pictures five metres apart say at sixty metres where somebody stands to a quarter of one. Only for
/// who is farther off does it fly on; there it is out of his reach and back at once.
const FROM_HERE_M: f32 = 50.0;
const LEADS_M: f32 = 34.0;
/// Pictures it keeps for that.
const KEPT: usize = 4;
/// Between two flights at least.
const AGAIN_S: f32 = 14.0;
/// Steps of somebody, or a shot, so near: the box away at once.
const STEPS_M: f32 = 30.0;
const SHOT_M: f32 = 38.0;
/// A shot between these is a reason to look.
const HEARD_M: (f32, f32) = (38.0, 200.0);
/// What was seen from above is believed so long, and no longer than it is known to some metres.
const BELIEVED_S: f32 = 20.0;
const BELIEVED_M: f32 = 35.0;
/// So fast somebody who has heard him may come, and nearer than this he must not be by now when the box is taken.
const COMES_M_S: f32 = 4.0;
const TOO_NEAR_M: f32 = 34.0;
/// Where he wants to come into sight of somebody: not so near that he is heard, not so far that he misses.
/// So far beside him a grenade still does its work.
const BURSTS_M: f32 = 4.0;
const NEAR_M: (f32, f32) = (14.0, 48.0);
/// He stops and looks when a piece of his way is done.
const PIECE_M: f32 = 6.5;
const ROUTE_AGAIN: u64 = 45;
/// Steps for which he is taken to stand still where he stood still.
const FRESH: u64 = 180;
/// Looks of a fifth of a second he waits for him at most; then he goes on as ever.
const MOST_WAITS: u32 = 70;

/// What came of it, for the counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Did {
    pub flights: u32,
    pub looks: u32,
    pub pairs: u32,
    /// Seconds with the box in his hands.
    pub s: f32,
    /// Flights that showed somebody, ways gone round, throws by it, moves of his own reckoning.
    pub found: u32,
    pub ways: u32,
    pub throws: u32,
    /// Times he went behind something because somebody came whom the drone had shown.
    pub hides: u32,
    /// Times he looked for cover to fly from.
    pub covers: u32,
    pub dropped: u32,
    pub shifts: u32,
    /// Lines of sight of his own that met one of the drone.
    pub crossed: u32,
    pub ms: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Flight {
    #[default]
    Down,
    /// Since when, which way he wants to know, and how far before him the point is led that the camera looks at.
    Up(u64, f32, f32),
}

/// What the box says of the drone just now.
#[derive(Clone, Copy, Debug)]
struct Box_ {
    cam: AirCam,
    about: P,
    steep: f32,
    off: f32,
    /// Metres over the ground.
    high: f32,
    left: u32,
    load: bool,
    speed: P,
}

#[derive(Clone, Debug, Default)]
pub struct Scout {
    pub eyes: Eyes,
    pub rules: Rules,
    pub map: Option<Above>,
    pub known: Vec<Somebody>,
    pub did: Did,
    flight: Flight,
    box_: Option<Box_>,
    /// What is added to where the drone says it is to have it in his own reckoning; and how high he stood when it went up.
    off: P,
    level: f32,
    /// The last pictures and how each was taken: of these one is the other half of a pair.
    last: std::collections::VecDeque<(GameFrame, AirCam)>,
    flew_at: Option<u64>,
    /// The way he goes round, and when it was found.
    way: Vec<P>,
    way_at: u64,
    /// So many looks he waits where that ended.
    waits: u32,
    /// The places of the map are among those he keeps.
    handed: bool,
    threw_at: u64,
    /// Said over the radio up to here.
    told_at: u64,
    dice: u64,
    /// Where the drone was when it last saw anybody.
    saw_from: Option<[f32; 3]>,
}

fn way_of(a: P, b: P) -> f32 {
    (b[0] - a[0]).atan2(b[1] - a[1])
}

impl Survivor {
    /// He may use a drone, if the rules know of any. Another way to know depth than its pictures is for drills.
    pub fn flies_by(&mut self, eyes: Option<(Eyes, Rules)>) {
        self.above = eyes.map(|(eyes, rules)| Box::new(Scout { eyes, rules, ..Scout::default() }));
    }

    pub fn box_did(&self) -> Did {
        self.above.as_ref().map_or(Did::default(), |a| a.did)
    }

    /// What the drone shows, before he decides: its two pictures, where it is from where it took off, and who is in them if he is told that.
    pub(super) fn scouts_from_above(&mut self, game: &Battle, told: bool) {
        let at = self.behind.stands_at();
        let now = game.step;
        let Some(a) = self.above.as_mut().filter(|a| a.flight != Flight::Down) else { return };
        let (Some(cam), Some(d)) = (AirCam::of(game), game.sees_from_above()) else {
            a.box_ = None;
            a.last.clear();
            return;
        };
        let begun = Instant::now();
        let me = game.player();
        if a.box_.is_none() {
            // It rose out of his hands: where that was it has in its own numbers, and he in his.
            (a.off, a.level) = ([at[0] - me.x, at[1] - me.z], me.y);
            if a.map.as_ref().is_none_or(|m| m.known_about(at, 8.0) < 0.2) {
                a.map = Some(Above::about([at[0] + 20.0 * self.pitch.sin(), at[1]]));
            }
        }
        a.box_ = Some(Box_ { cam, about: [d.about[0] + a.off[0], d.about[2] + a.off[1]], steep: d.steep, off: d.far, high: d.at[1] - game.land.surface(d.at[0], d.at[2]), left: d.left, load: d.load.is_some(), speed: [d.speed[0], d.speed[2]] });
        let high = a.box_.expect("just said").high;
        if game.fighters[game.me].kit.change > 0 || high < 4.0 || !game.sees_his_screen() {
            return;
        }
        a.did.looks += 1;
        a.dice = a.dice.wrapping_add(0x9e37_79b9);
        // The one from farthest away that is still a pair with this.
        let partner = a.last.iter().enumerate().filter_map(|(i, (_, c))| flown(&cam, c, high).map(|base| (i, base))).max_by(|p, q| p.1.total_cmp(&q.1));
        let people = if told { whom_it_sees(game, &cam) } else { Vec::new() };
        let map = a.map.as_mut().expect("made when it rose");
        let (off, mut twins, mut flight) = (a.off, None, None);
        match a.eyes {
            Eyes::None => {}
            Eyes::Pictures => {
                let frame = picture(game, &cam);
                twins = by_twins(game, &cam, Some(&frame));
                if let Some(d) = &twins {
                    map.learns(d, Some(&frame).filter(|_| cam.tube == 0), &people, off, now);
                }
                if let Some(d) = partner.and_then(|(i, _)| by_flight((&frame, &cam), (&a.last[i].0, &a.last[i].1), high)) {
                    a.did.pairs += 1;
                    map.learns(&d, Some(&frame).filter(|_| cam.tube == 0), &people, off, now);
                    flight = Some(d);
                }
                a.last.push_back((frame, cam));
            }
            Eyes::Ruler => {
                let d = by_a_ruler(game, &cam, TWINS_M, a.dice);
                map.learns(&d, None, &people, off, now);
                if let Some((_, base)) = partner {
                    a.did.pairs += 1;
                    let d = by_a_ruler(game, &cam, base, a.dice ^ 77);
                    map.learns(&d, None, &people, off, now);
                    flight = Some(d);
                }
                a.last.push_back((GameFrame { width: 0, height: 0, rgb: Vec::new() }, cam));
                twins = Some(d);
            }
        }
        while a.last.len() > KEPT {
            a.last.pop_front();
        }
        let fixes: Vec<_> = people.iter().filter_map(|s| map.stands(&cam, s, twins.as_ref(), flight.as_ref(), off, a.level)).filter(|f| f.wrong < 12.0).collect();
        if !fixes.is_empty() {
            a.saw_from = Some([cam.at[0] + off[0], cam.at[1], cam.at[2] + off[1]]);
        }
        follows(&mut a.known, &fixes, now);
        a.did.ms += begun.elapsed().as_secs_f32() * 1000.0;
    }

    /// Whom it believes to be where, the one that matters most first: known well, and near.
    pub(super) fn knows_from_above(&self) -> Option<(Somebody, P, f32)> {
        let a = self.above.as_ref()?;
        let at = self.behind.stands_at();
        a.known.iter().filter(|s| self.now.saturating_sub(s.seen) as f32 / (STEPS_PER_S as f32) < BELIEVED_S).map(|s| { let (p, wrong) = s.by_now(self.now); (*s, p, wrong) }).filter(|k| k.2 < BELIEVED_M).min_by(|a, b| (far(a.1, at) + 2.0 * a.2).total_cmp(&(far(b.1, at) + 2.0 * b.2)))
    }

    /// For the log: whom the drone has shown, and how well it knows them.
    pub fn says_whom_it_knows(&self) -> String {
        self.above.as_ref().map_or(String::new(), |a| a.known.iter().map(|k| format!("({:.1},{:.1} +-{:.1} seen {} looks {} goes {:.1} +-{:.1} still {}) ", k.at[0], k.at[1], k.wrong, k.seen, k.looks, k.goes[0].hypot(k.goes[1]), k.pace_wrong, k.stands_still())).collect())
    }

    /// For the log: whom it has seen from above since then, and where.
    pub fn has_seen_from_above(&self, since: u64) -> Vec<[f32; 2]> {
        self.above.as_ref().map_or(Vec::new(), |a| a.known.iter().filter(|k| a.box_.is_some() && k.seen >= since).map(|k| k.at).collect())
    }

    /// For the log: how many seconds ago the drone, or his own eye after it, saw whom he goes by.
    pub fn knows_from_above_for(&self) -> Option<f32> {
        self.knows_from_above().map(|k| self.now.saturating_sub(k.0.seen) as f32 / STEPS_PER_S as f32)
    }

    /// How far off somebody in this direction is whom the drone has seen: better than by the ear.
    pub(super) fn is_so_far_off(&self, way: f32) -> Option<f32> {
        let at = self.behind.stands_at();
        let a = self.above.as_ref()?;
        a.known.iter().filter(|s| self.now < s.seen + 300).map(|s| { let (p, wrong) = s.by_now(self.now); (p, wrong) }).filter(|(p, wrong)| *wrong < 9.0 && turn_between(way, way_of(at, *p)).abs() < 0.1 + wrong / far(at, *p).max(5.0)).map(|(p, _)| far(at, p)).min_by(f32::total_cmp)
    }

    /// Whether somebody is upon him: then the box goes away, and is not taken.
    fn is_pressed(&self, signs: &Signs) -> bool {
        let near = |k: NoiseKind, metres: f32, age: f32| self.sounds.beliefs(k, self.now).iter().any(|b| b.metres < metres && b.age < age);
        signs.hurt || near(NoiseKind::Steps, STEPS_M, 2.5) || near(NoiseKind::Shot, SHOT_M, 4.0) || near(NoiseKind::Pin, 20.0, 2.0)
    }

    /// Why he would want to look from above, and which way.
    fn wants_to_know(&self, signs: &Signs) -> Option<(f32, f32)> {
        signs.heading?;
        let shot = self.sounds.beliefs(NoiseKind::Shot, self.now).into_iter().filter(|b| b.age < 7.0 && b.metres > HEARD_M.0 && b.metres < HEARD_M.1 && b.sure > 0.5 && b.metres - COMES_M_S * b.age > TOO_NEAR_M).min_by(|a, b| a.metres.total_cmp(&b.metres));
        // Open ground before a house or a village, or the way into the next zone.
        let crosses = self.want.filter(|_| self.hurry || self.house_m.is_some_and(|m| m > 30.0));
        let short = |metres: f32| OFF_M * STEEP.cos() + (metres - FROM_HERE_M).clamp(0.0, 35.0);
        shot.map(|b| (b.at, short(b.metres))).or(crosses.map(|w| (w, LEADS_M))).or_else(|| self.danger().filter(|d| d.2 > 4.0 && d.2 < 20.0 && d.1 - COMES_M_S * d.2 > TOO_NEAR_M).map(|d| (d.0, short(d.1))))
    }

    /// The box in his hands, or the reason to take it.
    pub(super) fn minds_the_box(&mut self, signs: &Signs, look: &Look) -> Option<Vec<StepInput>> {
        self.above.as_ref()?;
        // There is one box, and whoever is at a door or flies into a room has it.
        if self.flies_now() || self.rooms.task.is_some() {
            return None;
        }
        if let Some(act) = self.flies_it(signs) {
            return Some(act);
        }
        let a = self.above.as_ref()?;
        let fits = self.hands.pack.drone > 0 && signs.mag.is_some() && !signs.map_open && signs.aloft.is_none() && signs.speed.is_none() && !self.indoors && foe_free(look);
        let rested = a.flew_at.is_none_or(|at| self.now as f32 > at as f32 + AGAIN_S * STEPS_PER_S as f32);
        if !fits || !rested || self.is_pressed(signs) || self.seen_at.is_some_and(|at| self.now < at + 150) || !self.flies_for_the_others() {
            return None;
        }
        // Whom he has known of a moment ago he does not look for again.
        if self.knows_from_above().is_some_and(|k| self.now < k.0.seen + 240) {
            return None;
        }
        let (way, lead) = self.wants_to_know(signs)?;
        let now = self.now;
        if self.above.as_ref()?.rules != Rules::Anywhere && !self.behind.is_hidden() {
            // First something that stops rounds between them; the rules of cover take him there. Where there is none he does not fly.
            if !self.behind.is_busy() && self.third && self.behind.gets_cover_from(way, now) {
                self.above.as_mut()?.did.covers += 1;
            }
            return None;
        }
        let a = self.above.as_mut()?;
        (a.flight, a.did.flights, a.handed, a.waits) = (Flight::Up(now, way, lead), a.did.flights + 1, false, 0);
        a.way.clear();
        let mut act = Vec::new();
        // Low: he sees nothing of what comes meanwhile.
        if self.lies {
            self.stand(&mut act);
        } else if !self.low && self.behind.any() {
            act.push(StepInput::hold(&["c"], 1));
            self.low = true;
        }
        act.push(StepInput::hold(&[super::super::drone::KEY], 1));
        act.push(StepInput::wait(HANDS_FULL + 1));
        self.meant = 0.0;
        Some(act)
    }

    fn puts_it_away(&mut self) -> Vec<StepInput> {
        let now = self.now;
        if let Some(a) = self.above.as_mut() {
            if let Flight::Up(since, ..) = a.flight {
                a.did.s += now.saturating_sub(since) as f32 / STEPS_PER_S as f32;
            }
            (a.flight, a.flew_at, a.box_) = (Flight::Down, Some(now), None);
            a.last.clear();
            a.did.found += u32::from(a.known.iter().any(|s| now < s.seen + 60));
        }
        self.meant = 0.0;
        vec![StepInput::hold(&[super::super::drone::KEY], 1), StepInput::wait(HANDS_FULL)]
    }

    /// A look's worth of flying.
    fn flies_it(&mut self, signs: &Signs) -> Option<Vec<StepInput>> {
        let pressed = self.is_pressed(signs);
        let a = self.above.as_mut()?;
        let Flight::Up(since, way, lead) = a.flight else { return None };
        let Some(b) = a.box_ else {
            // It is gone: shot down, out of battery, or it never rose.
            (a.flight, a.flew_at) = (Flight::Down, Some(self.now));
            return None;
        };
        let s = self.now.saturating_sub(since) as f32 / STEPS_PER_S as f32;
        let at = self.behind.stands_at();
        let him = a.known.iter().filter(|k| self.now < k.seen + 20).min_by(|p, q| far(p.at, at).total_cmp(&far(q.at, at))).copied();
        // Something hangs there, and somebody stands still under it or nearly.
        if let Some(h) = him.filter(|h| b.load && h.stands_still() && !pressed && s < 2.5 * LONGEST_S && b.left > 25 * STEPS_PER_S) {
            return Some(self.drops_it_on(h, b));
        }
        let enough = him.is_some_and(|h| h.paced && h.pace_wrong < ENOUGH_M_S && h.looks >= ENOUGH_LOOKS && h.wrong < ENOUGH_M);
        let nobody = a.rules != Rules::Anywhere && s > NOBODY_S && a.known.iter().all(|k| k.seen < since);
        // Whoever was seen may have come nearer since: the rifle has to be up before he is here.
        let near = a.rules != Rules::Anywhere && a.known.iter().any(|k| k.seen > since && far(k.by_now(self.now).0, at) - COMES_M_S < TOO_NEAR_M * 0.8);
        if pressed || enough || nobody || near || s > LONGEST_S || b.left < 22 * STEPS_PER_S {
            return Some(self.puts_it_away());
        }
        // Round to where he wants to know, and up; the point goes on before him meanwhile.
        let here = (b.about[0] - at[0]) * way.sin() + (b.about[1] - at[1]) * way.cos();
        let turned = turn_between(b.round(), way);
        let more = (b.off < OFF_M) as i32;
        // The box goes away after so few looks that he who is upon him in ten seconds still meets a rifle.
        let nearer = s > NEARER_S && him.is_none();
        let (lead, steep) = if nearer { (lead + 18.0, STEEP + 0.3) } else { (lead, STEEP) };
        let goes = here < lead;
        let mut first = StepInput { dx: (turned / RAD_PER_COUNT) as i32, dy: ((steep - b.steep) / RAD_PER_COUNT) as i32, ..StepInput::wait(1) };
        first.dx = first.dx.clamp(-super::super::MAX_DX, super::super::MAX_DX);
        first.dy = first.dy.clamp(-MAX_DY, MAX_DY);
        let mut act = vec![first];
        // Straight there, and then sideways one way and back: that is where its depth comes from. Aslant it gives neither.
        let side = if (s / 3.2) as u32 % 2 == 0 { "d" } else { "a" };
        let keys: &[&str] = if goes { &["w"] } else { &[side] };
        act.push(StepInput { scroll: -more, ..StepInput::hold(keys, if goes { 9 } else { 6 }) });
        self.meant = 0.0;
        Some(act)
    }

    /// The drone over him who stands still, and what hangs under it let go when it will come down at his feet.
    fn drops_it_on(&mut self, him: Somebody, b: Box_) -> Vec<StepInput> {
        let (g, high) = (9.8f32, b.high.max(3.0));
        let falls = (2.0 * (high - 0.5) / g).sqrt();
        let a = self.above.as_ref().expect("it flies");
        let drone = [b.cam.at[0] + a.off[0], b.cam.at[2] + a.off[1]];
        let lands = [drone[0] + b.speed[0] * falls, drone[1] + b.speed[1] * falls];
        self.meant = 0.0;
        if far(lands, him.at) < 1.6 {
            if let Some(a) = self.above.as_mut() {
                a.did.dropped += 1;
            }
            return vec![StepInput { buttons: vec!["0".into()], ..StepInput::wait(2) }, StepInput::wait(4)];
        }
        // Straight down on him from sixteen metres; the point is led to him with the keys.
        let (s, c) = b.round().sin_cos();
        let off = [him.at[0] - b.about[0], him.at[1] - b.about[1]];
        let (ahead, right) = (off[0] * s + off[1] * c, off[0] * c - off[1] * s);
        let mut keys = Vec::new();
        for (by, plus, less) in [(ahead, "w", "s"), (right, "d", "a")] {
            if by.abs() > 0.8 {
                keys.push(if by > 0.0 { plus } else { less });
            }
        }
        let steps = ((ahead.abs().max(right.abs()) / 13.0 * 30.0) as u32).clamp(1, 8);
        let scroll = if b.off > 18.0 { 1 } else { 0 };
        vec![StepInput { dy: ((1.5 - b.steep) / RAD_PER_COUNT).clamp(-(MAX_DY as f32), MAX_DY as f32) as i32, ..StepInput::wait(1) }, StepInput { scroll, ..StepInput::hold(&keys, steps) }]
    }

    /// What he does on his feet with what the drone has shown.
    pub(super) fn acts_on_what_it_showed(&mut self, signs: &Signs, look: &Look) -> Option<Vec<StepInput>> {
        self.above.as_ref()?;
        if signs.map_open || signs.aloft.is_some() || signs.speed.is_some() || signs.mag.is_none() || self.indoors {
            return None;
        }
        self.takes_over_the_map();
        let (somebody, him, wrong) = self.knows_from_above()?;
        // Whom he has now before him, or who is upon him, he fights as ever.
        if look.sights.iter().any(|s| s.kind == SightKind::Person) || signs.hurt || self.seen_at.is_some_and(|at| at > somebody.seen) {
            self.above.as_mut()?.way.clear();
            return None;
        }
        let yaw = signs.heading?;
        let at = self.behind.stands_at();
        // He is the danger it minds: every rule about cover looks that way.
        // While it is believed it is as if he had been seen a moment ago.
        self.behind.foe_is_at(him, somebody.seen.max(self.now.saturating_sub(75)));
        if self.behind.is_busy() {
            // On the way behind something, or there: the rules of cover have his feet, and know now from which side to hide and where to come out.
            return None;
        }
        let a = self.above.as_ref()?;
        if a.eyes == Eyes::None {
            // Only the way and how far: it looks there, and that is all.
            return self.watches_there(yaw, way_of(at, him));
        }
        let map = a.map.as_ref()?;
        let said = crossed_views::regards(map, at, him);
        if let Some(act) = self.throws_by_the_map(signs, yaw, him, wrong, &said) {
            return Some(act);
        }
        if said.behind.is_none() && said.metres < 70.0 {
            self.above.as_mut()?.way.clear();
            return self.watches_there(yaw, way_of(at, him));
        }
        // Who comes is waited for, the rifle where he will come out: whoever runs to meet him is the one who is seen first. Only who stays is gone round.
        let comes = { let d = [at[0] - him[0], at[1] - him[1]]; (somebody.goes[0] * d[0] + somebody.goes[1] * d[1]) / said.metres.max(1.0) > 0.8 };
        if comes && self.gets_behind_in_time(way_of(at, him), said.metres) {
            return None;
        }
        if !comes && somebody.paced && self.above.as_ref()?.rules != Rules::Stays {
            if let Some(act) = self.goes_round_him(yaw, him, wrong, &said) {
                return Some(act);
            }
        }
        let to = self.where_he_will_appear(him, comes, &said).unwrap_or(way_of(at, him));
        self.watches_there(yaw, to)
    }

    /// The things of the map among those it gets behind, once for every flight; what it knows by its own look stays as it is.
    fn takes_over_the_map(&mut self) {
        let (now, at) = (self.now, self.behind.stands_at());
        let Some(a) = self.above.as_mut().filter(|a| !a.handed && a.flight == Flight::Down && a.did.looks > 0 && a.eyes != Eyes::None) else { return };
        a.handed = true;
        let news = a.map.as_ref().map_or(Vec::new(), |m| m.places(now));
        self.behind.covers.learns_from_above(news, at);
    }

    /// Something that will stand between them stands so near that he is behind it before the other one is here: there he goes, and the rules of cover do the rest.
    fn gets_behind_in_time(&mut self, way: f32, metres: f32) -> bool {
        let at = self.behind.stands_at();
        let reach = ((metres - 18.0) / COMES_M_S * 4.5 * 0.7).clamp(0.0, 16.0);
        let Some(place) = self.hiding_place(way, reach).filter(|_| self.third && reach > 2.0) else { return false };
        if behind::spot_behind(&place, way, at).is_none() {
            return false;
        }
        if let Some(a) = self.above.as_mut() {
            a.did.hides += 1;
            a.way.clear();
        }
        self.behind.sets_out(place, way, behind::Why::Fights);
        true
    }

    /// He turns there and holds still, his rifle ready, for some looks.
    fn watches_there(&mut self, yaw: f32, way: f32) -> Option<Vec<StepInput>> {
        // On his knees he is half as large and holds steadier, if he still sees over the ground from there.
        const LOW_EYE: f32 = 1.05;
        let at = self.behind.stands_at();
        let sees_low = self.above.as_ref().and_then(|a| a.map.as_ref()).is_some_and(|m| {
            let there = [at[0] + 15.0 * way.sin(), at[1] + 15.0 * way.cos()];
            m.ground_at(at).zip(m.ground_at(there)).is_some_and(|(g, h)| m.line([at[0], g + LOW_EYE, at[1]], [there[0], h + CHEST, there[1]]).by.is_none())
        });
        let a = self.above.as_mut()?;
        if a.waits >= MOST_WAITS {
            return None;
        }
        a.waits += 1;
        let off = turn_between(yaw, way);
        let mut act = if off.abs() > 0.12 || self.pitch.abs() > 0.03 { self.aim(off, -self.pitch) } else { Vec::new() };
        if !self.low && !self.lies && self.behind.any() && sees_low {
            self.low = true;
            act.push(StepInput::hold(&["c"], 1));
        }
        act.push(StepInput::wait(6));
        self.meant = 0.0;
        Some(act)
    }

    /// Beside which edge he comes into sight, if he goes on as he goes; else the nearer one.
    fn where_he_will_appear(&self, him: P, comes: bool, said: &Regard) -> Option<f32> {
        let at = self.behind.stands_at();
        let (k, _, _) = self.knows_from_above()?;
        let way = way_of(at, him);
        let right = [way.cos(), -way.sin()];
        if comes {
            // On the way he goes: the first place on it that can be seen from here.
            let map = self.above.as_ref()?.map.as_ref()?;
            let fast = k.goes[0].hypot(k.goes[1]).max(0.1);
            let on = (1..60).map(|n| [him[0] + k.goes[0] / fast * n as f32, him[1] + k.goes[1] / fast * n as f32]);
            if let Some(p) = on.take_while(|p| far(*p, at) > 3.0).find(|p| map.sees(at, *p).by.is_none()) {
                return Some(way_of(at, p));
            }
        }
        let goes = k.goes[0] * right[0] + k.goes[1] * right[1];
        let edge = if goes.abs() > 0.8 {
            // As far that way as it takes.
            let map = self.above.as_ref()?.map.as_ref()?;
            (1..40).map(|n| n as f32 * 0.25 * goes.signum()).find(|s| map.sees(at, [him[0] + right[0] * s, him[1] + right[1] * s]).by.is_none())?
        } else {
            said.edge?
        };
        Some(way + (edge / said.metres.max(3.0)).atan())
    }

    /// Piece by piece on a way that he does not see, to where he comes into sight.
    fn goes_round_him(&mut self, yaw: f32, him: P, wrong: f32, said: &Regard) -> Option<Vec<StepInput>> {
        let (at, now) = (self.behind.stands_at(), self.now);
        let fresh = self.knows_from_above()?.0.seen + FRESH > now;
        let a = self.above.as_mut()?;
        if said.metres < NEAR_M.0 || wrong > 9.0 {
            return None;
        }
        while a.way.first().is_some_and(|p| far(*p, at) < 1.3) {
            a.way.remove(0);
            if a.way.is_empty() {
                // There he should be in sight.
                a.waits = a.waits.min(MOST_WAITS / 2);
                return None;
            }
        }
        // He goes on: the way is looked for anew now and then, and when he has strayed from it.
        if a.way.is_empty() || now > a.way_at + ROUTE_AGAIN {
            let found = a.map.as_ref()?.way_round(at, him, NEAR_M)?;
            let long: f32 = found.windows(2).map(|p| far(p[0], p[1])).sum();
            if long > 75.0 || found.len() < 2 {
                return None;
            }
            a.did.ways += u32::from(a.way.is_empty());
            (a.way, a.way_at, a.waits) = (found[1..].to_vec(), now, 0);
        }
        let to = *a.way.first()?;
        let last = a.way.len() == 1;
        // Out into sight only of somebody who was there a moment ago. Else the corner is the better place: who comes round it meets a rifle.
        if last && !fresh {
            return None;
        }
        let (way, metres) = (way_of(at, to), far(at, to));
        let mut act = Vec::new();
        if last && metres < 4.0 {
            // Out into sight sideways, looking at him already: who turns first when he is seen turns too late.
            let face = way_of(to, him);
            act.extend(self.aim(turn_between(yaw, face), -self.pitch));
            let off = turn_between(face, way);
            let keys: Vec<&str> = [(off.cos() > 0.4, "w"), (off.cos() < -0.4, "s"), (off.sin() > 0.4, "d"), (off.sin() < -0.4, "a")].into_iter().filter(|k| k.0).map(|k| k.1).collect();
            self.stand(&mut act);
            let steps = ((metres / 3.4 * STEPS_PER_S as f32) as u32).clamp(3, 12);
            act.push(StepInput::hold(&keys, steps));
            self.meant = steps as f32 / STEPS_PER_S as f32 * 3.4;
            return Some(act);
        }
        // Not past the next corner, and not so far that nobody looks for long.
        self.run(&mut act, turn_between(yaw, way), way, metres.min(PIECE_M));
        self.want = None;
        Some(act)
    }

    /// Over what hides him, if he stands there still: the map says how far he is, how far that is and how high.
    fn throws_by_the_map(&mut self, signs: &Signs, yaw: f32, him: P, wrong: f32, said: &Regard) -> Option<Vec<StepInput>> {
        let (at, now) = (self.behind.stands_at(), self.now);
        let (somebody, _, _) = self.knows_from_above()?;
        let a = self.above.as_ref()?;
        let fit = signs.grenades > 0 && self.like && self.real && somebody.stands_still() && wrong < BURSTS_M && (12.0..36.0).contains(&said.metres) && matches!(said.behind, Some(What::Hard)) && (a.threw_at == 0 || now > a.threw_at + 240);
        if !fit {
            return None;
        }
        let (_, by, _) = a.map.as_ref()?.sees(at, him).by?;
        let high = a.map.as_ref()?.over_at(by);
        let (up, flight) = throws::arc(said.metres, Some((far(at, by), high)))?;
        self.above.as_mut()?.threw_at = now;
        self.above.as_mut()?.did.throws += 1;
        self.holds = [signs.grenades > 0, signs.smokes > 0, signs.stuns > 0];
        Some(self.throws_so(turn_between(yaw, way_of(at, him)), up, flight))
    }

    /// He has him before his rifle: then he fires, and does not turn his back to run behind something that a drone has shown him, unless that is a step or two
    /// away. Of five fights that were looked at he lost all five so: twice he had waited for him and was not even fired at yet, three times one hit sent
    /// him round at 13 to 30 metres.
    pub(super) fn has_him_first(&self, foe: Option<Sight>, signs: &Signs) -> bool {
        const A_STEP_M: f32 = 2.5;
        let Some(f) = foe.filter(|f| f.right.abs() < 0.35) else { return false };
        let showed = self.above.as_ref().is_some_and(|a| a.did.looks > 0);
        showed && signs.mag.is_some_and(|m| m > 5) && self.hiding_place(signs.heading.unwrap_or(0.0) + f.right, A_STEP_M).is_none()
    }

    /// Whether a burst that way would only strike a wall of the map: who is heard or remembered behind it is not fired at.
    pub(super) fn is_behind_a_wall_there(&self, way: f32) -> bool {
        let Some((a, (_, him, wrong))) = self.above.as_ref().zip(self.knows_from_above()) else { return false };
        let at = self.behind.stands_at();
        wrong < 2.0 && turn_between(way, way_of(at, him)).abs() < 0.05 && a.map.as_ref().is_some_and(|m| crossed_views::into_a_wall(m, at, him))
    }

    /// What its own depth says to stand about it laid on the map: where that lies best it stands itself.
    pub(super) fn finds_itself_on_the_map(&mut self, seen: &super::super::cover_sense::Seen, yaw: f32) {
        if self.above.is_none() {
            return;
        }
        let at = self.behind.stands_at();
        let mut saw = crossed_views::stands_about(seen, at, yaw);
        // And what he remembers; what he sees just now is among that too, and counts once.
        let more: Vec<_> = self.behind.covers.has_seen().into_iter().filter(|m| saw.iter().all(|s| far(s.0, m.0) > 0.7)).collect();
        saw.extend(more);
        let Some(a) = self.above.as_mut().filter(|a| a.eyes != Eyes::None) else { return };
        let Some(map) = &a.map else { return };
        let Some(s) = crossed_views::lies_best(map, &saw, at).filter(|s| s.fits > s.before + 0.12) else { return };
        a.did.shifts += 1;
        self.behind.is_moved_by(s.by);
    }

    /// Him in the picture and him from above are one man if the two lines of sight meet: then it knows how far he is, as no eye from one place does. He has
    /// gone on since the drone saw him, and that line is as unsure as he may have gone.
    pub(super) fn crosses_with_the_eye(&mut self, look: &Look, yaw: f32) {
        let at = self.behind.stands_at();
        let (now, pitch) = (self.now, self.pitch);
        let Some(a) = self.above.as_mut() else { return };
        let Some(from) = a.saw_from else { return };
        let ground = |p: P| a.map.as_ref().and_then(|m| m.ground_at(p)).unwrap_or(a.level);
        let eye = [at[0], ground(at) + 1.6, at[1]];
        for s in look.sights.iter().filter(|s| s.kind == SightKind::Person) {
            let mine = Ray::along(eye, yaw + s.right, pitch + s.up, 0.02);
            let met = a.known.iter().enumerate().filter(|(_, k)| k.seen < now && now < k.seen + 150).filter_map(|(i, k)| {
                let (p, wrong) = k.by_now(now);
                let d = [p[0] - from[0], ground(p) + 1.0 - from[1], p[1] - from[2]];
                let long = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(1.0);
                crossed_views::where_they_meet(&mine, &Ray { from, way: d.map(|v| v / long), wrong: wrong / long }).map(|m| (i, m))
            }).min_by(|a, b| a.1.gap.total_cmp(&b.1.gap));
            if let Some((i, m)) = met {
                let k = &mut a.known[i];
                (k.at, k.seen, k.wrong) = ([m.at[0], m.at[2]], now, m.wrong.clamp(0.4, 12.0));
                a.did.crossed += 1;
            }
        }
    }

    /// With others beside him one flies, he who is best hidden; and while he does the rest look about for him.
    fn flies_for_the_others(&self) -> bool {
        let Some(o) = &self.others else { return true };
        let mine = self.nearest_cover_m();
        o.squad.known(self.now).filter(|(_, m)| m.doing != super::super::squad::Doing::Down).all(|(k, m)| !m.flies && (m.cover > mine + 0.5 || (m.cover - mine).abs() <= 0.5 && o.squad.me < k))
    }

    pub(super) fn nearest_cover_m(&self) -> f32 {
        let at = self.behind.stands_at();
        if self.behind.is_hidden() || self.indoors {
            return 0.0;
        }
        self.behind.covers.places.iter().map(|p| far(p.middle, at)).fold(40.0, f32::min)
    }

    pub(super) fn holds_the_box(&self) -> bool {
        self.above.as_ref().is_some_and(|a| a.flight != Flight::Down)
    }

    /// Whom the drone has shown, for the radio: places on the island with their error and age. Each only once.
    pub(super) fn says_from_above(&mut self) -> Vec<super::super::squad::Spot> {
        let (at, now) = (self.behind.stands_at(), self.now);
        let Some(me) = self.on_the_island() else { return Vec::new() };
        let Some(a) = self.above.as_mut() else { return Vec::new() };
        let all = a.known.iter().filter(|k| k.seen > a.told_at && now < k.seen + 90).map(|k| super::super::squad::Spot { at: [k.at[0] - at[0] + me[0], k.at[1] - at[1] + me[1]], wrong: k.wrong, goes: k.goes, when: k.seen }).collect();
        a.told_at = now;
        all
    }

    /// The same from another: somebody he cannot have seen himself.
    pub(super) fn is_told_from_above(&mut self, all: &[super::super::squad::Spot]) {
        let at = self.behind.stands_at();
        let Some(me) = self.on_the_island() else { return };
        let now = self.now;
        let Some(a) = self.above.as_mut() else { return };
        for s in all {
            let p = [s.at[0] - me[0] + at[0], s.at[1] - me[1] + at[1]];
            // Each has his own place by the map, and that is good to some metres only.
            let fix = super::super::map_from_above::Fix { at: p, y: a.level, wrong: s.wrong + 2.5 };
            follows(&mut a.known, &[fix], s.when.min(now));
        }
    }
}

impl Box_ {
    fn round(&self) -> f32 {
        self.cam.yaw
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::map_from_above::{tests_house, tests_low_wall, Fix};
    use super::super::super::BattleConfig;
    use super::*;

    /// One who knows the house north of him by his drone, and somebody behind it who was seen twice, a second apart.
    fn knows(him: P, goes: P) -> Survivor {
        let mut p = Survivor::of(&BattleConfig { drones: true, ..BattleConfig::official_close() });
        p.now = 400;
        let mut a = Scout { map: Some(tests_house()), ..Scout::default() };
        a.did.looks = 5;
        for (k, when) in [(0.0f32, 330), (1.0, 360), (2.0, 390)] {
            follows(&mut a.known, &[Fix { at: [him[0] + goes[0] * k, him[1] + goes[1] * k], y: 0.0, wrong: 0.5 }], when);
        }
        p.above = Some(Box::new(a));
        p.behind.is_back_at([0.0, 4.0]);
        p
    }

    fn signs() -> Signs {
        Signs { heading: Some(0.0), mag: Some(30), spare: 90, health: 100.0, grenades: 2, ..Signs::default() }
    }

    #[test]
    fn who_stands_still_behind_something_gets_a_grenade_over_it_if_an_arm_can_throw_so() {
        // Over four metres of house nothing comes down right behind it: there is one strength to a throw.
        let mut p = knows([0.0, 28.0], [0.0; 2]);
        let (_, him, wrong) = p.knows_from_above().unwrap();
        let said = crossed_views::regards(p.above.as_ref().unwrap().map.as_ref().unwrap(), [0.0, 4.0], him);
        assert_eq!(said.behind, Some(What::Hard));
        assert!(p.throws_by_the_map(&signs(), 0.0, him, wrong, &said).is_none());
        p.above.as_mut().unwrap().map = Some(tests_low_wall());
        let said = crossed_views::regards(p.above.as_ref().unwrap().map.as_ref().unwrap(), [0.0, 4.0], him);
        assert_eq!(said.behind, Some(What::Hard));
        let act = p.throws_by_the_map(&signs(), 0.0, him, wrong, &said).expect("24 metres, over what is as high as a man");
        assert!(act.iter().any(|s| s.presses("0")) && p.box_did().throws == 1);
        assert!(p.throws_by_the_map(&signs(), 0.0, him, wrong, &said).is_none(), "not two at once");
        let mut p = knows([0.0, 28.0], [3.0, 0.0]);
        p.above.as_mut().unwrap().map = Some(tests_low_wall());
        let (_, him, wrong) = p.knows_from_above().unwrap();
        assert!(p.throws_by_the_map(&signs(), 0.0, him, wrong, &said).is_none(), "who walks is not there any more");
    }

    #[test]
    fn who_comes_round_the_house_is_waited_for_at_the_edge_he_comes_to() {
        let p = knows([0.0, 28.0], [3.0, -1.5]);
        let (_, him, _) = p.knows_from_above().unwrap();
        let said = crossed_views::regards(p.above.as_ref().unwrap().map.as_ref().unwrap(), [0.0, 4.0], him);
        let way = p.where_he_will_appear(him, true, &said).unwrap();
        assert!((0.1..0.8).contains(&way), "to the right, where he goes: {way}");
    }

    #[test]
    fn nobody_fires_at_the_wall_he_is_behind() {
        let p = knows([0.0, 28.0], [0.0; 2]);
        assert!(p.is_behind_a_wall_there(0.0) && !p.is_behind_a_wall_there(0.5));
    }

    #[test]
    fn the_box_is_not_taken_with_steps_close_by() {
        let mut p = knows([0.0, 28.0], [0.0; 2]);
        assert!(!p.is_pressed(&signs()));
        assert!(p.is_pressed(&Signs { hurt: true, ..signs() }));
        p.above.as_mut().unwrap().known.clear();
        assert!(p.wants_to_know(&signs()).is_none(), "and not without a reason");
    }
}
