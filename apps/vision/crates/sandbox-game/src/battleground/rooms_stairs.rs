//! Up the stairs to somebody who was heard above: first beside their foot with the rifle on the edge of the floor above, then up along the wall, slowly, with
//! the rifle on that edge as it comes nearer, and at the head a look to every side before anything else. On trial by the word `climbs`: whoever waits above has
//! his rifle on the head of the stairs, and it lost (one against one, 40 houses, 2027-01-01: won .10 and lived .62 with it, .22 and .85 without). Which way stairs go the player is told here
//! ([`told_stairs`]): no eye names them yet, and without that it stays below as it always did.

use super::super::rooms::STOREY;
use super::rooms_in::{away, way, P};
use super::*;

/// Beside the foot, on the side of the room.
const BESIDE_M: f32 = 0.9;
/// Steps it looks up before it goes, and pieces it goes up in.
const LOOKS: u32 = 12;
const PIECE: u32 = 5;
const HEARD_M: f32 = 16.0;
const NEAR_M: f32 = 8.5;
const LASTS: u64 = 25 * STEPS_PER_S as u64;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Up {
    Comes,
    Looks,
    Climbs,
    Above(u32),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Climb {
    stairs: (P, P),
    /// The side of the room, to the right of who goes up.
    side: f32,
    stage: Up,
    since: u64,
}

/// Diagnosis only: foot and head of the stairs before his eyes, from where he stands on the ground floor, and on which side of them the room is.
pub fn told_stairs(game: &Battle) -> Option<(P, P, f32)> {
    let me = game.player();
    let (house, storey) = game.room_of([me.x, me.y + 0.1, me.z])?;
    let home = &game.houses[house];
    let (foot, head) = home.stairs.filter(|_| storey == 0)?;
    let eye = me.eye();
    let seen = [foot, head].iter().any(|p| turn_between(game.looks(), (p[0] - me.x).atan2(p[2] - me.z)).abs() < 0.8 && !game.blocked(eye, [p[0], home.floor + 1.2, p[2]]));
    let middle = [(home.lo[0] + home.hi[0]) / 2.0 - foot[0], (home.lo[1] + home.hi[1]) / 2.0 - foot[2]];
    let up = (head[0] - foot[0]).atan2(head[2] - foot[2]);
    let right = middle[0] * up.cos() - middle[1] * up.sin();
    seen.then_some(([foot[0] - me.x, foot[2] - me.z], [head[0] - me.x, head[2] - me.z], right.signum()))
}

impl Survivor {
    /// None: nobody is heard above, or it knows of no stairs, or the word is not among those tried.
    pub(super) fn goes_up(&mut self, signs: &Signs, foe: Option<Sight>, yaw: f32) -> Option<Vec<StepInput>> {
        // Up to somebody who has the head of the stairs before his rifle it goes only with something that goes first.
        if !on_trial("climbs") && (signs.stuns + signs.grenades == 0 && self.rooms.climb.is_none() || !self.rooms.places || on_trial("stays-below")) {
            return None;
        }
        let at = self.behind.stands_at();
        if let Some((foot, head, side)) = self.rooms.told_stairs.take() {
            let on = |p: P| [p[0] + at[0], p[1] + at[1]];
            let stairs = (on(foot), on(head));
            self.rooms.stairs = Some((stairs, side, self.now));
            if let Some(c) = &mut self.rooms.climb { c.stairs = stairs; }
        }
        // The ear says so itself; or somebody is heard close by, it looks there, and nobody is there: steps on the floor above sound hardly higher than level.
        let above = || [NoiseKind::Steps, NoiseKind::Reload, NoiseKind::Shot].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).any(|b| b.age < 8.0 && (b.up > 0.4 && b.metres < HEARD_M || foe.is_none() && b.metres < NEAR_M && turn_between(yaw, b.at).abs() < 0.6));
        if std::env::var_os("BATTLE_ROOMS").is_some() {
            eprintln!("[BATTLE STAIRS] t{} indoors {} stairs {} steps {:?}", self.now, self.indoors, self.rooms.stairs.is_some(), self.sounds.beliefs(NoiseKind::Steps, self.now).iter().map(|b| (b.up, b.age, b.metres)).collect::<Vec<_>>());
        }
        if self.rooms.climb.is_none() && self.indoors && !self.hurry && signs.health > 50.0 && (above() || self.rooms.knows_of_him && foe.is_none() && self.rooms.climbed_for < 1 && self.now > 40) {
            self.rooms.climbed_for += 1;
            let (stairs, side, _) = self.rooms.stairs.filter(|s| self.now < s.2 + 30 * STEPS_PER_S as u64)?;
            self.rooms.climb = Some(Climb { stairs, side, stage: Up::Comes, since: self.now });
        }
        let mut c = self.rooms.climb?;
        if self.now > c.since + LASTS || self.hurry {
            self.rooms.climb = None;
            return None;
        }
        if let Some(f) = foe.filter(|_| signs.mag.is_some_and(|m| m > 0)) {
            return self.fires_in_a_room(signs, f, yaw, &[]);
        }
        let (foot, head) = c.stairs;
        let up = way(foot, head);
        let long = away(foot, head).max(1.0);
        let along = (at[0] - foot[0]) * up.sin() + (at[1] - foot[1]) * up.cos();
        // How high its eye is by how far up it has come, and the edge over which somebody above looks down.
        let eye = 1.6 + STOREY * ((along - 0.6) / (long - 1.2)).clamp(0.0, 1.0);
        let edge = |from: P| ((STOREY + 1.1 - eye) / away(from, head).max(0.8)).atan();
        let act = match c.stage {
            Up::Comes => {
                let to = [foot[0] + up.cos() * c.side * BESIDE_M - up.sin() * 0.3, foot[1] - up.sin() * c.side * BESIDE_M - up.cos() * 0.3];
                if away(at, to) < 0.4 || self.now > c.since + 8 * STEPS_PER_S as u64 {
                    c.stage = Up::Looks;
                    let mut act = self.aim(turn_between(yaw, way(at, head)), edge(at) - self.pitch);
                    act.push(StepInput::wait(LOOKS));
                    act
                } else {
                    self.sidles(yaw, to, way(at, to), false, 10, &[])
                }
            }
            Up::Looks if self.rooms.climbs_at.is_none() && signs.stuns + signs.grenades > 0 && !on_trial("throws-nothing") => {
                match self.throws_up(signs, yaw, c.stairs, c.side) {
                    Some(act) => act,
                    // No throw comes up there from here. Without one it stays below.
                    None if on_trial("climbs") => { c.stage = Up::Climbs; vec![StepInput::wait(1)] }
                    None => { self.rooms.climb = None; return None; }
                }
            }
            Up::Looks if self.rooms.climbs_at.is_some_and(|t| self.now + 3 < t) => {
                // Until it has burst.
                let mut act = self.aim(turn_between(yaw, way(at, head)), edge(at) - self.pitch);
                act.push(StepInput::wait((self.rooms.climbs_at.unwrap_or(0).saturating_sub(self.now) as u32).clamp(1, 8)));
                act
            }
            Up::Looks => {
                self.rooms.climbs_at = None;
                c.stage = Up::Climbs;
                self.sidles(yaw, foot, up, true, 14, &[])
            }
            Up::Climbs if along < long - 0.5 => {
                // Along the wall, away from the open side.
                let to = [foot[0] + up.sin() * (along + 1.2) - up.cos() * c.side * 0.2, foot[1] + up.cos() * (along + 1.2) + up.sin() * c.side * 0.2];
                let mut act = self.aim(turn_between(yaw, way(at, to)), edge(at) - self.pitch);
                act.push(StepInput::hold(&["w"], PIECE));
                act
            }
            Up::Climbs => {
                c.stage = Up::Above(4);
                self.aim(turn_between(yaw, up + c.side * PI / 2.0), -self.pitch)
            }
            Up::Above(0) => {
                self.rooms.climb = None;
                self.rooms.did.climbed += 1;
                return Some(vec![StepInput::wait(1)]);
            }
            Up::Above(n) => {
                c.stage = Up::Above(n - 1);
                // To the room, behind it along the stairs it came by, and on.
                let to = [up + c.side * 0.4, up + c.side * 1.5, up + c.side * 2.9, up + c.side * 1.9][n as usize % 4];
                let mut act = self.aim(turn_between(yaw, to), -self.pitch);
                act.push(StepInput::wait(2));
                act
            }
        };
        self.rooms.climb = Some(c);
        Some(act)
    }
}
