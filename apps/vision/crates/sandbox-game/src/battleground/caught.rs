//! It walked and sees what it saw: its shoulder is caught at the post of a door, or something low stands before its feet.
//!
//! Only runs by the map were asked whether they came anywhere, at the next look at the map. Whoever saw a rifle through an open door walked at it, and at the
//! next look saw it as far off as before: one player stood so at the post of a door for nine minutes, with a room before it that it could have
//! walked into by one step to the right (977214, our own island, 2026-12-31).

use super::super::cover_sense::{still_there, Stood};
use super::*;

/// It means to have come so far since the picture was taken: less is a step, and a step changes little.
const MEANT_M: f32 = 1.2;
/// So many looks are kept. One at the map and one to the side lie between two that look the same way.
const KEPT: usize = 4;
/// So far from there it is another place.
const ELSEWHERE_M: f32 = 3.0;
/// And after so many steps it is another time.
const LATER: u64 = 10 * STEPS_PER_S as u64;

#[derive(Clone, Debug)]
struct Seen {
    frame: GameFrame,
    /// Where it stood, if it is told that.
    feet: Option<[f32; 2]>,
    heading: f32,
    at: [f32; 2],
    stood: Stood,
    /// What else it reckons by its own steps: where it is beside its cover, since the last map, and how far from the house it wants into.
    beside: [f32; 2],
    since: (f32, f32),
    house_m: Option<f32>,
    /// The map was read after it.
    mapped: bool,
}

/// Where it was caught last and when, how often in a row, whether it went to the right first, and whether it was on its way to a thing.
#[derive(Clone, Copy, Debug)]
struct Hold {
    at: [f32; 2],
    when: u64,
    times: u32,
    right: bool,
    thing: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Caught {
    seen: Vec<Seen>,
    last: Option<Hold>,
    /// How often in all.
    pub times: u32,
}

impl Caught {
    /// An act was cut short by whoever plays it: how far it came nobody knows.
    pub fn forgets(&mut self) {
        self.seen.clear();
    }
}

impl Survivor {
    /// Before it decides. The way out, if it did not come away from where it was.
    pub(super) fn comes_free(&mut self, frame: &GameFrame, signs: &Signs, look: &Look) -> Option<Vec<StepInput>> {
        if signs.aloft.is_some() || signs.speed.is_some() || !self.vaults || on_trial("no-comes-free") || self.told_all && self.rooms.places {
            // Who is told all in the drill for rooms has no scenery drawn: two empty pictures are alike wherever he went.
            self.caught.seen.clear();
            return None;
        }
        let thing = self.passed.was_going();
        if signs.map_open {
            self.caught.seen.iter_mut().for_each(|s| s.mapped = true);
            return None;
        }
        // A leaf that has withstood its boot is kicked again, or opened: the rule for doors knows that better.
        if signs.door == Some(true) {
            self.caught.seen.clear();
            return None;
        }
        let (heading, at, stood) = (self.faces.or(signs.heading)?.rem_euclid(std::f32::consts::TAU), self.passed.stands_at(), self.how_it_stood());
        let apart = |a: [f32; 2]| (a[0] - at[0]).hypot(a[1] - at[1]);
        let same = |s: &Seen| turn_between(s.heading, heading).abs() < 0.02 && (s.stood.pitch - stood.pitch).abs() < 0.01 && (s.stood.third, s.stood.stance) == (stood.third, stood.stance);
        let before = self.caught.seen.iter().rev().find(|s| same(s)).filter(|s| apart(s.at) > MEANT_M && s.feet.zip(self.feet).map_or_else(|| still_there(&s.frame, frame, &stood), |(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.2)).map(|s| (s.at, s.beside, s.since, s.house_m, s.mapped));
        let Some((was, beside, since, house_m, mapped)) = before else {
            self.caught.seen.retain(|s| !same(s) || apart(s.at) < 0.05);
            if !self.caught.seen.iter().any(same) {
                self.caught.seen.push(Seen { frame: frame.clone(), feet: self.feet, heading, at, stood, beside: self.behind.stands_at(), since: self.since, house_m: self.house_m, mapped: false });
            }
            let more = self.caught.seen.len().saturating_sub(KEPT);
            self.caught.seen.drain(..more);
            return None;
        };
        // Nothing of what it meant to come happened.
        self.passed.is_back_at(was);
        self.behind.is_back_at(beside);
        if mapped {
            (self.since, self.house_m) = ((0.0, 0.0), self.house_m.map(|m| m + self.meant));
        } else {
            (self.since, self.house_m) = (since, house_m);
        }
        self.caught.times += 1;
        // Whoever goes behind something or fights from there has his own answer to it.
        if !foe_free(look) || self.behind.is_busy() {
            return None;
        }
        // Away from what is nearest to its way, then twice as far to the other side; then it leaves what it went for.
        let (times, right, thing) = match self.caught.last.filter(|l| (l.at[0] - was[0]).hypot(l.at[1] - was[1]) < ELSEWHERE_M && self.now < l.when + LATER) {
            Some(l) => (l.times + 1, l.right, l.thing || thing),
            None => (1, away_to_the_right(&look.ways), thing),
        };
        self.caught.last = Some(Hold { at: was, when: self.now, times, right, thing });
        (self.meant, self.on_the_way) = (0.0, false);
        let to_the_right = right == (times % 2 == 1);
        let aside = if to_the_right { "d" } else { "a" };
        self.last_way = None;
        if times < 3 {
            return Some(vec![StepInput::hold(&[aside], 5 * times), StepInput::hold(&["w"], 10)]);
        }
        if thing {
            self.passed.stands_before_it(self.now);
        }
        // And the way it wanted is shut till the map says that it stands elsewhere.
        (self.failed, self.legs, self.want) = (Some(heading), 0, None);
        let back = if to_the_right { 2.0 } else { -2.0 };
        let mut act = turn(back, &[]);
        act.push(StepInput::hold(&["w"], 15));
        Some(act)
    }
}

/// From the middle to both sides: where one of the two ways is shut and the other is not, it is the shut one that holds it.
fn away_to_the_right(ways: &[f32]) -> bool {
    let (left, right) = ways.split_at(ways.len() / 2);
    let shut = |w: f32| w < 1.0;
    left.iter().rev().zip(right).find(|(l, r)| shut(**l) != shut(**r)).is_none_or(|(l, _)| shut(*l))
}

#[cfg(test)]
mod tests {
    use super::super::super::BattleConfig;
    use super::*;

    /// Told by its eye alone: at the post of a door with something to pick up in the room before it.
    #[test]
    fn at_the_post_of_a_door_it_steps_aside_and_comes_in() {
        let mut b = Battle::new(977_401, BattleConfig { bots: 1, ..BattleConfig::official_close() });
        // He is far away and does nothing. With nobody left the match would be over, and nobody would move.
        b.stand(1, (60.0, 60.0), 0);
        b.fighters[1].lets_him_stand();
        let (mut came, mut asked, mut told, mut without) = (0, 0, 0, 0);
        for d in 0..b.doors.len() {
            if asked == 12 {
                break;
            }
            let at = b.door_at(d);
            b.sets_door(d, 1.0);
            // Beside the post, outside, looking in and a little to the post.
            let (out, half) = b.door_way(d);
            let place = |far: f32, aside: f32| [at[0] + out.sin() * far + out.cos() * aside, at[1], at[2] + out.cos() * far - out.sin() * aside];
            let p = place(0.55, (half + 0.05) * if asked % 2 == 0 { 1.0 } else { -1.0 });
            if !b.room_for(p) || !b.room_for(place(-1.5, 0.0)) || (b.land.surface(p[0], p[2]) - at[1]).abs() > 0.3 {
                continue;
            }
            asked += 1;
            let inside = |b: &Battle| { let f = b.player(); (f.x - at[0]) * out.sin() + (f.z - at[2]) * out.cos() < -0.5 };
            // Whoever only walks on stays there.
            b.set_down(p[0], p[2], out + std::f32::consts::PI);
            b.fighters[0].y = at[1];
            b.act(&[StepInput::hold(&["w"], 60)]).unwrap();
            without += u32::from(inside(&b));
            let mut player = Survivor::of(&b.config);
            b.set_down(p[0], p[2], out + std::f32::consts::PI);
            b.fighters[0].y = at[1];
            b.third = false;
            player.third = false;
            for _ in 0..8 {
                let frame = b.frame();
                player.now = b.step;
                player.faces = Some(b.player().yaw);
                let signs = Signs { heading: player.faces, ..Signs::default() };
                let look = Look { ways: told_ways(&b), ..Look::default() };
                let act = player.comes_free(&frame, &signs, &look).unwrap_or_else(|| vec![StepInput::hold(&["w"], 20)]);
                player.passed.goes(player.faces.unwrap(), &act);
                b.act(&act).unwrap();
                if inside(&b) {
                    break;
                }
            }
            println!("door {d}: in {}, caught {} times, first to the right {:?}", inside(&b), player.caught.times, player.caught.last);
            came += u32::from(inside(&b));
            told += u32::from(player.caught.times > 0);
        }
        println!("{came} of {asked} came in, {without} without it, {told} noticed that they were caught");
        assert!(asked == 12 && told >= 9 && came >= 11 && without <= 3, "{came} and without {without}, {told} noticed, of {asked}");
    }

    /// Who is told all gets no picture of the world, and two of those are alike wherever he stands.
    #[test]
    fn pictures_that_were_not_painted_hold_nobody_up() {
        let (mut p, frame, signs, look) = before_a_wall();
        let run = vec![StepInput::hold(&["w"], 20)];
        let mut caught = |feet: [[f32; 2]; 2]| {
            (p.caught, p.now) = (Default::default(), 900);
            p.feet = Some(feet[0]);
            assert!(p.comes_free(&frame, &signs, &look).is_none());
            p.passed.goes(p.faces.or(signs.heading).unwrap(), &run);
            (p.feet, p.now) = (Some(feet[1]), 920);
            p.comes_free(&frame, &signs, &look).is_some()
        };
        assert!(!caught([[10.0, 10.0], [10.0, 13.0]]), "he has come three metres");
        assert!(caught([[10.0, 10.0], [10.0, 10.05]]), "and here he has not");
    }

    /// By the map it has come nowhere near as far as by its keys: along a wall.
    #[test]
    fn whoever_slid_along_a_wall_is_put_back_by_the_map_and_what_he_saw_before_stays() {
        let mut p = Survivor::of(&BattleConfig::official_close());
        let cell = p.cell_m();
        p.behind.is_back_at([0.0, 0.0]);
        p.minds_a_slide((100.0 / cell, 100.0 / cell));
        p.behind.is_back_at([0.0, 30.0]);
        p.now = 300;
        p.minds_a_slide((102.0 / cell, 108.0 / cell));
        let at = p.behind.stands_at();
        assert!((at[0] - 2.0).hypot(at[1] - 8.0) < 0.1 && p.slid == 1, "{at:?}");
        // What the map reads a little beside moves nobody.
        p.minds_a_slide((105.0 / cell, 108.0 / cell));
        assert!(p.slid == 1 && p.behind.stands_at() == at);
    }

    /// A player that sees the same picture whatever it does.
    fn before_a_wall() -> (Survivor, GameFrame, Signs, Look) {
        let mut b = Battle::new(977_403, BattleConfig { bots: 1, ..BattleConfig::official_close() });
        let at = b.door_at(0);
        b.set_down(at[0] + 6.0, at[2] + 6.0, 0.0);
        let mut p = Survivor::of(&b.config);
        (p.faces, p.now) = (Some(0.0), 9000);
        (p, b.frame(), Signs { heading: Some(0.0), ..Signs::default() }, Look::default())
    }

    /// It looks, and means to run three metres.
    fn runs(p: &mut Survivor, frame: &GameFrame, signs: &Signs, look: &Look) -> Option<Vec<StepInput>> {
        let act = p.comes_free(frame, signs, look);
        p.passed.goes(0.0, &[StepInput::hold(&["w"], 20)]);
        p.now += 25;
        act
    }

    #[test]
    fn what_did_not_happen_is_taken_back_everywhere_and_the_third_time_it_leaves() {
        let (mut p, frame, signs, look) = before_a_wall();
        (p.house_m, p.want, p.legs) = (Some(25.0), Some(0.0), 3);
        assert!(runs(&mut p, &frame, &signs, &look).is_none());
        (p.house_m, p.since, p.meant) = (Some(16.0), (0.0, 9.0), 9.0);
        p.behind.is_back_at([0.0, 9.0]);
        assert!(runs(&mut p, &frame, &signs, &look).is_some_and(|a| a.len() == 2));
        assert_eq!((p.house_m, p.since, p.meant, p.behind.stands_at()), (Some(25.0), (0.0, 0.0), 0.0, [0.0, 0.0]));
        assert!(runs(&mut p, &frame, &signs, &look).is_some() && p.want.is_some());
        assert!(runs(&mut p, &frame, &signs, &look).is_some() && (p.want, p.legs, p.failed) == (None, 0, Some(0.0)));
        // Half a minute later it is another time, and it tries the side first.
        p.now += 900;
        assert!(runs(&mut p, &frame, &signs, &look).is_some_and(|a| a.len() == 2));
    }

    #[test]
    fn doors_and_cover_have_their_own_answers() {
        let (mut p, frame, signs, look) = before_a_wall();
        runs(&mut p, &frame, &signs, &look);
        let shut = Signs { door: Some(true), ..signs };
        assert!(runs(&mut p, &frame, &shut, &look).is_none() && p.caught.times == 0);
        runs(&mut p, &frame, &signs, &look);
        p.behind.has_a_task_for_a_test();
        assert!(runs(&mut p, &frame, &signs, &look).is_none() && p.caught.times == 1);
        p.behind.leaves();
        assert!(runs(&mut p, &frame, &signs, &look).is_some());
        // Nobody knows how far an act came that was cut short.
        p.caught.forgets();
        assert!(runs(&mut p, &frame, &signs, &look).is_none());
    }

    #[test]
    fn who_walks_over_open_ground_is_not_caught() {
        let mut b = Battle::new(977_402, BattleConfig { bots: 1, ..BattleConfig::official_close() });
        // He is far away and does nothing. With nobody left the match would be over, and nobody would move.
        b.stand(1, (60.0, 60.0), 0);
        b.fighters[1].lets_him_stand();
        let (mut wrong, mut walks) = (0, 0);
        let mut player = Survivor::of(&b.config);
        for k in 0..40u32 {
            let s = b.config.size_m;
            let (x, z) = (s * (0.3 + 0.01 * k as f32), s * (0.35 + 0.007 * (k * 7 % 40) as f32));
            if !b.free(x, z) || b.land.height(x, z) < 1.0 {
                continue;
            }
            b.set_down(x, z, k as f32);
            for _ in 0..4 {
                player.now = b.step;
                player.faces = Some(b.player().yaw);
                let signs = Signs { heading: player.faces, ..Signs::default() };
                let frame = b.frame();
                let from = (b.player().x, b.player().z);
                let said = player.comes_free(&frame, &signs, &Look::default()).is_some();
                let act = [StepInput::hold(&["w"], 20)];
                player.passed.goes(player.faces.unwrap(), &act);
                b.act(&act).unwrap();
                let gone = (b.player().x - from.0).hypot(b.player().z - from.1);
                walks += u32::from(gone > 2.0);
                wrong += u32::from(said && gone > 2.0);
            }
        }
        println!("{wrong} of {walks} walks over open ground were taken for being caught");
        assert!(walks > 80 && wrong * 50 <= walks, "{wrong} of {walks}");
    }
}
