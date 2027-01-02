//! Bots in rooms, where the rules have it ([`BattleConfig::rooms`]): those who know how wait beside the door or in a corner that the door does not show, with the
//! rifle on the door, when they have heard somebody come; and they go in to somebody as the player does, in a simpler form: along the wall, round the edge
//! of the door with the rifle on what comes into view, and then in and out of the doorway at once. The low and the calm ones do as they always did.
//!
//! All metres are assumed.

use super::*;
use crate::battleground::rooms::{Room, STOREY};

/// So far off somebody outside may be for it to wait for him.
const COMES_M: f32 = 32.0;
/// Of its place: off the wall, and past the frame of a door.
const OFF_IT: f32 = 0.65;
const PAST_IT: f32 = 0.8;
/// Looks in from so far out show what a place hides.
const LOOKS_FROM: f32 = 3.0;
/// The arc round the edge of a door, and how it goes on it.
const ARC_M: f32 = 1.2;
const ENDS: f32 = 1.7;
const SOFTLY: f32 = 1.7;
const GIVES_UP: u64 = 360;

/// Where it waits and in which room, or how far it has come at a door.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::battleground) struct AtDoor {
    /// The place, and where it bends on the way there, if something stands in the straight way.
    waits: Option<(Room, (f32, f32), Option<(f32, f32)>, u64)>,
    door: Option<(usize, f32, u64)>,
}

/// An opening as somebody in front of it has it: how far out, and how far along.
fn of(at: [f32; 3], out: f32, p: (f32, f32)) -> (f32, f32) {
    let ((dx, dz), (s, c)) = ((p.0 - at[0], p.1 - at[2]), out.sin_cos());
    (dx * s + dz * c, dx * c - dz * s)
}

fn place(at: [f32; 3], out: f32, far: f32, along: f32) -> (f32, f32) {
    let (s, c) = out.sin_cos();
    (at[0] + s * far + c * along, at[2] + c * far - s * along)
}

impl Battle {
    /// Whom it knows of is outside of the room it is in and not to be seen: it waits for him where the door does not show it.
    pub(super) fn waits_in_a_room(&mut self, i: usize, known: Known, far: f32, skill: &Skill) -> bool {
        if !self.config.rooms || skill.cover == 0.0 || self.in_works() || far > COMES_M {
            return false;
        }
        let f = &self.fighters[i];
        let (here, y, now) = ((f.x, f.z), f.y, self.step);
        let Some(room) = self.room_of([f.x, f.y + 0.1, f.z]) else { return false };
        if self.room_of([known.at.0, y + 0.1, known.at.1]) == Some(room) {
            return false;
        }
        let spot = match f.mind.at_door.waits.filter(|w| w.0 == room && now < w.3 + 600) {
            Some((_, spot, bend, _)) => (spot, bend),
            None => {
                let Some((spot, bend)) = self.hidden_from_the_doors(i, room) else { return false };
                self.fighters[i].mind.at_door.waits = Some((room, spot, bend, now));
                (spot, bend)
            }
        };
        let (spot, bend) = spot;
        let off = (spot.0 - here.0).hypot(spot.1 - here.1);
        if off > 0.45 && !self.fighters[i].mind.at_door.waits.is_some_and(|w| now > w.3 + 90) {
            let to = bend.unwrap_or(spot);
            if bend.is_some() && (to.0 - here.0).hypot(to.1 - here.1) < 0.35 {
                self.fighters[i].mind.at_door.waits = Some((room, spot, None, now));
            }
            let way = (to.0 - here.0).atan2(to.1 - here.1);
            self.fighters[i].yaw += turn_between(self.fighters[i].yaw, way).clamp(-skill.turn, skill.turn);
            return self.walk(i, way, 4.0);
        }
        self.settle(i);
        // At the door he is nearest to.
        let doors: Vec<[f32; 3]> = self.houses[room.0].openings.iter().filter(|o| !o.window && o.storey == room.1).map(|o| o.at).collect();
        let to = doors.into_iter().min_by(|a, b| { let d = |p: &[f32; 3]| (p[0] - known.at.0).hypot(p[2] - known.at.1); d(a).total_cmp(&d(b)) });
        let to = to.or_else(|| self.houses[room.0].flight(room.1.saturating_sub(1)).map(|s| if room.1 == 0 { s.0 } else { s.1 }));
        let Some(to) = to else { return true };
        self.turn_to(i, (to[0] - here.0).atan2(to[2] - here.1), skill);
        self.fighters[i].pitch = 0.0;
        // Whom it has just heard it expects at once; else it lets the rifle sink when its arms are heavy.
        let f = &mut self.fighters[i];
        f.mind.waits_up = f.arms.can_wait_up(now < known.step + 60);
        true
    }

    /// Of the corners, the places beside the doors and all others that the furniture leaves free, the one that the fewest looks from outside reach, and of
    /// those the nearest; and where to bend on the way.
    fn hidden_from_the_doors(&self, i: usize, room: Room) -> Option<((f32, f32), Option<(f32, f32)>)> {
        let (f, h) = (&self.fighters[i], &self.houses[room.0]);
        let level = h.floor + room.1 as f32 * STOREY;
        let all: Vec<_> = h.openings.iter().filter(|o| o.storey == room.1 && !o.is_well(h.floor)).collect();
        let inset = OFF_IT + 0.1;
        let corners = [0, 1, 2, 3].map(|k| (if k % 2 == 0 { h.lo[0] + inset } else { h.hi[0] - inset }, if k / 2 == 0 { h.lo[1] + inset } else { h.hi[1] - inset }));
        let beside = all.iter().filter(|o| !o.window).flat_map(|o| [-1.0f32, 1.0].map(|side| place(o.at, o.out, -OFF_IT, side * (1.1 + PAST_IT))));
        let shown = |p: (f32, f32)| {
            all.iter().flat_map(|o| [-1.2f32, 0.0, 1.2].map(|k| place(o.at, o.out, LOOKS_FROM, k * LOOKS_FROM))).filter(|q| {
                // A door that is shut now will stand open then: the line has to miss it.
                !all.iter().any(|o| {
                    let ((a, along), (b, other)) = (of(o.at, o.out, *q), of(o.at, o.out, p));
                    a > 0.0 && b < 0.0 && (along + (other - along) * a / (a - b)).abs() < 1.1
                })
            }).count()
        };
        // Openings through which nothing sees it, out of three looks each.
        let seen = |p: (f32, f32)| all.len() * 3 - shown(p);
        let costs = |p: (f32, f32)| seen(p) as f32 * 2.5 + (p.0 - f.x).hypot(p.1 - f.z);
        let free = |p: &(f32, f32)| (self.support(p.0, p.1, level + 0.1) - level).abs() < 0.3 && self.room_for([p.0, level, p.1]);
        // Straight before a door one may pass and not wait.
        let off_the_doors = |p: &(f32, f32)| all.iter().filter(|o| !o.window).all(|o| of(o.at, o.out, *p).1.abs() > 1.1);
        let many = |k: usize| ((h.hi[k] - h.lo[k] - 2.0 * inset) / 0.7).max(0.0) as usize;
        let about: Vec<(f32, f32)> = if self.config.furnished { (0..=many(0)).flat_map(|a| (0..=many(1)).map(move |b| (a, b))).map(|(a, b)| (h.lo[0] + inset + a as f32 * 0.7, h.lo[1] + inset + b as f32 * 0.7)).filter(free).collect() } else { Vec::new() };
        let mut all: Vec<_> = corners.into_iter().chain(beside).filter(free).chain(about.iter().copied().filter(off_the_doors)).map(|p| (costs(p), p)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let here = (f.x, f.z);
        let bends: Vec<(f32, f32)> = about.into_iter().filter(|p| self.goes_straight(here, *p, level)).collect();
        let far = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
        all.into_iter().find_map(|(_, p)| {
            if self.goes_straight(here, p, level) {
                return Some((p, None));
            }
            let by = bends.iter().filter(|b| self.goes_straight(**b, p, level)).min_by(|a, b| (far(here, **a) + far(**a, p)).total_cmp(&(far(here, **b) + far(**b, p))))?;
            Some((p, Some(*by)))
        })
    }

    fn goes_straight(&self, from: (f32, f32), to: (f32, f32), level: f32) -> bool {
        let steps = ((from.0 - to.0).hypot(from.1 - to.1) / 0.3).ceil().max(1.0);
        (1..=steps as u32).all(|k| {
            let t = k as f32 / steps;
            self.room_for([from.0 + (to.0 - from.0) * t, level, from.1 + (to.1 - from.1) * t])
        })
    }

    /// Beside an open door, with something to throw and him in there whom it has heard: in it goes, off a wall if it has to (throw_plans.rs).
    pub(super) fn throws_in_first(&mut self, i: usize, at: &[(f32, f32)]) -> bool {
        use crate::battleground::throw_plans::{told_place, What};
        let f = &self.fighters[i];
        if !self.config.inertia || f.stuns + f.grenades == 0 || f.throw_left > 0 {
            return false;
        }
        let what = if f.stuns > 0 { What::Stun } else { What::Frag };
        let Some(place) = told_place(self, i) else { return false };
        let all = at.iter().filter_map(|p| place.throw_at(&[[0.0, 0.0]], [p.0 - f.x, place.floor, p.1 - f.z], what)).filter(|t| !t.shows && t.misses < if what == What::Stun { 5.0 } else { 3.4 });
        let Some(t) = all.min_by(|a, b| a.misses.total_cmp(&b.misses)) else { return false };
        let f = &mut self.fighters[i];
        (f.yaw, f.pitch, f.throw_hard, f.throw_flight, f.moving) = (t.yaw, t.pitch, if t.soft { crate::battleground::throw_plans::SOFT } else { 1.0 }, if what == What::Frag { t.flight } else { 0 }, false);
        self.pull_pin(i, if what == What::Stun { LootKind::Stun } else { LootKind::Grenade });
        true
    }

    /// It wants to somebody who is in a house, and is outside itself: by the door nearest to it, along the wall and round the edge. True: it is at that.
    pub(super) fn goes_in_by_the_rules(&mut self, i: usize, known: Known, skill: &Skill) -> bool {
        if !self.config.rooms || self.in_works() {
            return false;
        }
        let f = &self.fighters[i];
        let (here, y, now) = ((f.x, f.z), f.y, self.step);
        if self.room_of([f.x, f.y + 0.1, f.z]).is_some() {
            // It is in: if it comes out again, it begins anew.
            self.fighters[i].mind.at_door.door = None;
            return false;
        }
        let holds_him = |h: usize| { let b = &self.houses[h]; (b.lo[0]..b.hi[0]).contains(&known.at.0) && (b.lo[1]..b.hi[1]).contains(&known.at.1) };
        // The door it has chosen is that of the house he is in, and no longer that when he has left it.
        let (door, mut angle, since) = match f.mind.at_door.door.filter(|d| now < d.2 + GIVES_UP && holds_him(self.door(d.0).house as usize)) {
            Some(d) => d,
            None => {
                let Some(h) = (0..self.houses.len()).find(|h| holds_him(*h)) else {
                    self.fighters[i].mind.at_door.door = None;
                    return false;
                };
                let near = |d: &usize| (self.door_at(*d)[0] - here.0).hypot(self.door_at(*d)[2] - here.1);
                let Some(d) = (0..self.doors.len()).filter(|d| self.door(*d).house as usize == h && (self.door_at(*d)[1] - y).abs() < 1.5 && of(self.door_at(*d), self.door(*d).out, here).0 > 0.3).min_by(|a, b| near(a).total_cmp(&near(b))) else { return false };
                (d, 0.0, now)
            }
        };
        let (at, out, half) = (self.door_at(door), self.door(door).out, self.door_way(door).1);
        let (far, along) = of(at, out, here);
        let side = if along < 0.0 { -1.0 } else { 1.0 };
        let goes = |b: &mut Battle, to: (f32, f32), look: f32, speed: f32| {
            b.turn_to(i, look, skill);
            b.fighters[i].pitch = 0.0;
            let off = (to.0 - here.0).hypot(to.1 - here.1);
            if off > 0.08 { b.sets_his_feet(i, (to.0 - here.0).atan2(to.1 - here.1), speed.min(off * 30.0)); } else { b.fighters[i].moving = false; }
            off
        };
        // What it has thrown is not to meet it in the door: back beside the frame until that is over.
        if self.config.inertia && self.flying.iter().any(|g| g.by == i) {
            let hides = place(at, out, 0.75, side * (half + PAST_IT + 0.4));
            goes(self, hides, out + std::f32::consts::PI, 4.3);
            return true;
        }
        let frame = place(at, out, 0.0, side * half);
        let look = (frame.0 - here.0).atan2(frame.1 - here.1) + side * 0.2;
        if angle == 0.0 {
            // Along the wall to the place beside the frame.
            let (spot, wide) = (place(at, out, 0.75, side * (half + PAST_IT)), place(at, out, 1.2, side * (half + 2.6)));
            let to = if along.abs() > half + 0.4 && (far < 2.0 || along.abs() - half > far) { spot } else { wide };
            let way = (to.0 - here.0).atan2(to.1 - here.1);
            let off = goes(self, to, if (spot.0 - here.0).hypot(spot.1 - here.1) < 1.5 { look } else { way }, 4.3);
            if to == spot && off < 0.3 {
                if self.is_shut(door) {
                    if !self.doors[door].opens {
                        self.turns_door(i, door);
                    }
                } else if now < known.step + 90 && self.throws_in_first(i, &[known.at]) {
                    // Heard or seen just now. And when it has burst it goes in at once.
                    self.fighters[i].mind.at_door.door = Some((door, 10.0, since));
                    return true;
                } else {
                    angle = 0.4;
                }
            }
        } else if angle < ENDS {
            let to = place(at, out, 0.1 + ARC_M * angle.sin(), side * (half + ARC_M * angle.cos()));
            if goes(self, to, look, SOFTLY) < 0.12 {
                angle += 0.06;
            }
        } else if angle < 5.0 && self.config.inertia {
            // All of the room was before its rifle but the corners beside this door, and he is in there: so he is in one of them.
            angle = 10.0;
            self.fighters[i].mind.at_door.door = Some((door, angle, since));
            let corners = [-1.0f32, 1.0].map(|s| place(at, out, -0.85, s * (half + 1.5)));
            if self.throws_in_first(i, &corners) {
                return true;
            }
        } else {
            // In, and out of the doorway at once: inside other rules have it.
            let to = if far > 0.4 && along.abs() > (half - 0.38).max(0.0) { place(at, out, 0.4, 0.0) } else { place(at, out, -0.9, 0.0) };
            goes(self, to, out + std::f32::consts::PI, 4.7);
        }
        let f = &mut self.fighters[i];
        (f.mind.at_door.door, f.mind.waits_up) = (Some((door, angle, since)), angle > 0.0 && f.arms.can_wait_up(true));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::room_drills::{set, Scene};
    use super::super::super::StepInput;
    use super::*;

    const ONE: Scene = Scene::ONE;

    #[test]
    fn who_has_heard_somebody_come_waits_where_the_shut_door_will_not_show_him() {
        let (mut hidden, mut all, mut aims) = (0, 0, 0);
        for seed in 980_501..980_513 {
            let Some((mut b, house)) = set(seed, ONE) else { continue };
            b.fighters[0].health = 1e6;
            (0..110).for_each(|_| b.advance(&StepInput::wait(1)));
            let f = &b.fighters[1];
            if !f.alive || f.mind.known.is_none_or(|k| k.seen) {
                continue;
            }
            let h = b.houses[house].clone();
            let doors: Vec<_> = h.openings.iter().filter(|o| !o.window && o.storey == 0).collect();
            // Straight before any of the doors nobody sees him when it is open.
            let seen = doors.iter().any(|o| of(o.at, o.out, (f.x, f.z)).1.abs() < 1.0);
            let on_a_door = doors.iter().any(|o| turn_between(f.yaw, (o.at[0] - f.x).atan2(o.at[2] - f.z)).abs() < 0.1);
            all += 1;
            hidden += u32::from(!seen && b.room_of([f.x, f.y + 0.1, f.z]).is_some());
            aims += u32::from(on_a_door);
            if seen || !on_a_door {
                println!("{seed}: seen {seen}, at a door {on_a_door}, {:?} from {:?}", f.mind.at_door.waits, (f.x, f.z));
                println!("{:?} {:?} known {:?} moving {}", b.room_of([f.x, f.y + 0.1, f.z]), b.houses[house].lo, f.mind.known, f.moving);
            }
        }
        println!("{hidden} hidden and {aims} at a door of {all}");
        assert!(all >= 6 && hidden * 10 >= all * 8 && aims * 10 >= all * 8);
    }

    #[test]
    fn a_door_and_a_hiding_place_are_those_of_the_house_he_is_in() {
        // One with a place to hide in.
        let hides = |(b, house): &(Battle, usize)| b.hidden_from_the_doors(1, (*house, 0)).is_some();
        let (mut b, house) = (980_501..980_540).filter_map(|s| set(s, ONE)).find(hides).expect("a house");
        let (me, he) = ((b.fighters[0].x, b.fighters[0].z), (b.fighters[1].x, b.fighters[1].z));
        b.stand(1, me, 0);
        b.set_down(he.0, he.1, 0.0);
        let (skill, step) = (Level::High.skill(), b.step);
        let known = |at: (f32, f32)| Known { who: 0, at, step, seen: false };
        assert!(b.goes_in_by_the_rules(1, known(he), skill));
        let door = b.fighters[1].mind.at_door.door.expect("it has chosen one");
        assert!(b.door(door.0).house as usize == house);
        // It has gone round the edge; then he is heard out in the open: nothing leads it into the empty house.
        b.fighters[1].mind.at_door.door = Some((door.0, ENDS, door.2));
        assert!(!b.goes_in_by_the_rules(1, known((me.0 + 3.0, me.1)), skill) && b.fighters[1].mind.at_door.door.is_none());
        // Once in, the door is done with.
        b.fighters[1].mind.at_door.door = Some((door.0, ENDS, door.2));
        b.stand(1, he, 0);
        b.fighters[1].y = b.houses[house].floor;
        assert!(!b.goes_in_by_the_rules(1, known(he), skill) && b.fighters[1].mind.at_door.door.is_none());
        // And a place to wait in belongs to its room.
        let room = b.room_of([he.0, b.fighters[1].y + 0.1, he.1]).expect("it is in");
        b.fighters[1].mind.at_door.waits = Some(((house + 1, 0), me, None, step));
        b.waits_in_a_room(1, known(me), 12.0, skill);
        let (of, spot, _, _) = b.fighters[1].mind.at_door.waits.unwrap();
        assert!(of == room && spot != me && b.room_of([spot.0, b.fighters[1].y + 0.1, spot.1]) == Some(room));
    }

    #[test]
    fn by_the_rules_of_before_they_do_as_they_did() {
        let Some((mut b, _)) = (980_501..980_520).find_map(|s| set(s, Scene { old_bots: true, ..ONE })) else { panic!("no house") };
        (0..60).for_each(|_| b.advance(&StepInput::wait(1)));
        assert!(b.fighters[1].mind.at_door.waits.is_none() && b.fighters[1].mind.at_door.door.is_none());
    }

    #[test]
    fn outside_it_comes_along_the_wall_and_round_the_edge_of_the_door_and_in() {
        let (mut inside, mut all) = (0, 0);
        for seed in 980_520..980_532 {
            let Some((mut b, house)) = set(seed, ONE) else { continue };
            // They change places: he who wants in is the bot.
            let (me, he) = ((b.fighters[0].x, b.fighters[0].z), (b.fighters[1].x, b.fighters[1].z));
            b.set_down(he.0, he.1, 0.0);
            b.stand(1, me, 0);
            (b.fighters[0].health, b.goes_on) = (1e6, true);
            let skill = Level::High.skill();
            let mut shown = 0;
            for _ in 0..360 {
                let known = Known { who: 0, at: he, step: b.step, seen: false };
                let at = (b.fighters[1].x, b.fighters[1].z);
                if b.room_of([at.0, b.fighters[1].y + 0.1, at.1]).is_some() || !b.goes_in_by_the_rules(1, known, skill) {
                    break;
                }
                let h = &b.houses[house];
                shown += u32::from(h.openings.iter().filter(|o| !o.window).any(|o| { let (out, along) = of(o.at, o.out, at); b.door_shut(o) && (0.0..3.0).contains(&out) && along.abs() < 0.4 }));
                b.swing_doors();
                b.step += 1;
            }
            let f = &b.fighters[1];
            all += 1;
            inside += u32::from(b.room_of([f.x, f.y + 0.1, f.z]).is_some_and(|r| r.0 == house));
            assert!(shown < 12, "{seed}: it stood {shown} steps before a shut door");
        }
        println!("{inside} of {all} went in");
        assert!(all >= 8 && inside * 10 >= all * 6);
    }
}
