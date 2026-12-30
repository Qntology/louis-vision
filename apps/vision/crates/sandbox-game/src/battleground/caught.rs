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

#[derive(Clone, Debug)]
struct Seen {
    frame: GameFrame,
    heading: f32,
    at: [f32; 2],
    stood: Stood,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Caught {
    seen: Vec<Seen>,
    /// Where it was caught last, how often in a row, and whether it went to the right first.
    last: Option<([f32; 2], u32, bool)>,
    /// How often in all.
    pub times: u32,
}

impl Survivor {
    /// Before it decides. The way out, if it did not come away from where it was.
    pub(super) fn comes_free(&mut self, frame: &GameFrame, signs: &Signs, look: &Look) -> Option<Vec<StepInput>> {
        if signs.aloft.is_some() || signs.speed.is_some() || !self.vaults || on_trial("no-comes-free") {
            self.caught.seen.clear();
            return None;
        }
        if signs.map_open {
            return None;
        }
        let (heading, at, stood) = (self.faces.or(signs.heading)?.rem_euclid(std::f32::consts::TAU), self.passed.stands_at(), self.how_it_stood());
        let apart = |a: [f32; 2]| (a[0] - at[0]).hypot(a[1] - at[1]);
        let same = |s: &Seen| turn_between(s.heading, heading).abs() < 0.02 && (s.stood.pitch - stood.pitch).abs() < 0.01 && (s.stood.third, s.stood.stance) == (stood.third, stood.stance);
        let before = self.caught.seen.iter().rev().find(|s| same(s)).filter(|s| apart(s.at) > MEANT_M && still_there(&s.frame, frame, &stood)).map(|s| s.at);
        let Some(was) = before else {
            self.caught.seen.retain(|s| !same(s) || apart(s.at) < 0.05);
            if !self.caught.seen.iter().any(same) {
                self.caught.seen.push(Seen { frame: frame.clone(), heading, at, stood });
            }
            let more = self.caught.seen.len().saturating_sub(KEPT);
            self.caught.seen.drain(..more);
            return None;
        };
        self.passed.is_back_at(was);
        self.caught.times += 1;
        if !foe_free(look) {
            return None;
        }
        // Away from what is nearest to its way, then twice as far to the other side; then it leaves what it went for.
        let (times, right) = match self.caught.last.filter(|l| (l.0[0] - was[0]).hypot(l.0[1] - was[1]) < ELSEWHERE_M) {
            Some((_, times, right)) => (times + 1, right),
            None => (1, away_to_the_right(&look.ways)),
        };
        self.caught.last = Some((was, times, right));
        let to_the_right = right == (times % 2 == 1);
        let aside = if to_the_right { "d" } else { "a" };
        self.last_way = None;
        if times < 3 {
            return Some(vec![StepInput::hold(&[aside], 5 * times), StepInput::hold(&["w"], 10)]);
        }
        self.passed.stands_before(self.now);
        self.passed.stands_before_it(self.now);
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
