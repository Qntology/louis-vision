//! A player that uses its senses: takes what lies near, keeps inside the next zone, shoots at whom it sees, turns to
//! what it hears, heals behind the front. It knows the world only through the screen's signs and its [`Senses`].

use std::f32::consts::TAU;

use serde::Serialize;

use super::player::{read_signs, turn, Chart, Signs};
use super::senses::{matched, same_noise, same_sight, told_noises, told_sights, Noise, Senses, Sight, SightKind};
use super::view::MAP_PX;
use super::world::{turn_between, Battle};
use super::{Repeat, StepInput, MAX_DY, RAD_PER_COUNT};
use crate::render::GameFrame;

/// Diagnosis only: which senses are exchanged for the truth. Shows where a match is lost; never a score.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub people: bool,
    pub things: bool,
    pub sounds: bool,
}

impl Told {
    pub fn any(self) -> bool {
        self != Told::default()
    }
}

/// Right and asked, for every stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Looks {
    pub signs: (u32, u32),
    pub people: (u32, u32),
    pub things: (u32, u32),
    pub sounds: (u32, u32),
    /// Runs that brought the player nearer to where it wanted to go.
    pub ways: (u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Doing {
    Nothing,
    Running { to: f32, from: (f32, f32) },
}

#[derive(Clone, Debug)]
pub struct Survivor {
    lies: bool,
    pitch: f32,
    doing: Doing,
    side: f32,
    stuck: u32,
    chart: Chart,
    /// Goes round something: this way for so many more runs.
    detour: Option<(f32, u32)>,
    /// Looks since something to take was last run to, so that one thing out of reach does not hold it for ever.
    after_thing: u32,
    alarm: u32,
    pub looks: Looks,
}

impl Default for Survivor {
    fn default() -> Self {
        Survivor { lies: false, pitch: 0.0, doing: Doing::Nothing, side: 1.0, stuck: 0, chart: Chart::default(), detour: None, after_thing: 0, alarm: 0, looks: Looks::default() }
    }
}

fn press(key: &str, wait: u32) -> Vec<StepInput> {
    vec![StepInput::hold(&[key], 1), StepInput::wait(wait)]
}

impl Survivor {
    /// Turns and looks up or down at once.
    fn aim(&mut self, right: f32, up: f32) -> Vec<StepInput> {
        let mut steps = turn(right, &[]);
        let mut dy = -(up / RAD_PER_COUNT).round() as i32;
        self.pitch += up;
        for i in 0.. {
            let part = dy.clamp(-MAX_DY, MAX_DY);
            if part == 0 {
                break;
            }
            if i == steps.len() {
                steps.push(StepInput::wait(1));
            }
            steps[i].dy = part;
            dy -= part;
        }
        steps
    }

    fn stand(&mut self, act: &mut Vec<StepInput>) {
        if self.lies {
            self.lies = false;
            act.extend(press("z", 1));
        }
    }

    pub fn decide(&mut self, signs: &Signs, sights: &[Sight], noises: &[Noise]) -> Vec<StepInput> {
        self.alarm = self.alarm.saturating_sub(1);
        let armed = signs.mag.is_some();
        let nearest = |kind: SightKind| sights.iter().filter(move |s| s.kind == kind).copied();
        if let (Some(mag), Some(foe)) = (signs.mag, nearest(SightKind::Person).min_by(|a, b| a.right.abs().total_cmp(&b.right.abs()))) {
            self.doing = Doing::Nothing;
            if mag > 0 {
                self.alarm = 6;
                let mut act = self.aim(foe.right, foe.up);
                act.push(StepInput { buttons: vec!["0".into(), "1".into()], repeat: Repeat(9), ..Default::default() });
                return act;
            }
        }
        if signs.mag.is_some_and(|m| m < 10) && signs.spare > 0 {
            self.doing = Doing::Nothing;
            return press("r", 68);
        }
        if signs.can_pick && self.after_thing < 40 {
            self.doing = Doing::Nothing;
            self.after_thing += 4;
            return press("f", 1);
        }
        let (Some(heading), Some(at), Some((zx, zy, r))) = (signs.heading, signs.place, signs.next_zone) else { return vec![StepInput::wait(20)] };
        let heading = heading.rem_euclid(TAU);
        if let Some(noise) = noises.iter().filter(|n| armed && self.alarm == 0 && (n.shot || self.lies)).max_by_key(|n| n.shot) {
            // Whoever shoots or walks near is looked for.
            if noise.right.abs() > 0.5 {
                self.alarm = 3;
                self.doing = Doing::Nothing;
                return self.aim(noise.right, -self.pitch);
            }
        }
        let mut act = Vec::new();
        if self.pitch.abs() > 0.02 {
            act.extend(self.aim(0.0, -self.pitch));
        }
        let (dx, dy) = (zx - at.0, zy - at.1);
        let (far, inside) = (dx.hypot(dy), dx.hypot(dy) < r * 0.8);
        // Things are worth a way while the zone is not far.
        self.after_thing = self.after_thing.saturating_sub(1);
        let thing = nearest(SightKind::Thing).filter(|_| (inside || far < r + MAP_PX as f32 * 0.12) && self.after_thing < 25).max_by(|a, b| (-a.up).total_cmp(&-b.up));
        if let Some(thing) = thing {
            self.stand(&mut act);
            self.after_thing += 2;
            self.doing = Doing::Nothing;
            // The lower in the picture, the nearer it lies.
            let metres = (1.5 / (-thing.up).max(0.05).tan()).clamp(0.4, 12.0);
            act.extend(turn(thing.right, &[]));
            act.push(StepInput::hold(&["w"], (metres / 4.3 * 30.0) as u32 + 1));
            return act;
        }
        if far < (r * if armed { 0.55 } else { 0.35 }).max(1.5) {
            self.doing = Doing::Nothing;
            if signs.health < 75.0 && signs.medkits > 0 {
                act.extend([StepInput::hold(&["7"], 1), StepInput::wait(125)]);
            } else if !self.lies {
                self.lies = true;
                act.extend(press("z", 2));
            } else {
                // Looks about while it lies.
                act.extend(turn(0.9 * self.side, &[]));
                act.push(StepInput::wait(20));
            }
            return act;
        }
        self.stand(&mut act);
        let stopped = match self.doing {
            Doing::Running { to, from } if (from.0 - at.0).hypot(from.1 - at.1) < 0.45 => Some(to),
            _ => None,
        };
        if let Some(to) = stopped {
            if self.stuck == 0 {
                self.chart.bump(at.0 + to.sin(), at.1 + to.cos());
            }
            self.stuck += 1;
            // Wider and wider to one side, then to the other: out of corners and through doors.
            if self.stuck % 5 == 0 {
                self.side = -self.side;
            }
            self.detour = Some((to + self.side * 0.8, 2));
        } else {
            self.stuck = self.stuck.saturating_sub(1);
        }
        let way = match self.detour.take() {
            Some((way, left)) => {
                self.detour = (left > 1).then_some((way, left - 1));
                way
            }
            None => {
                let next = self.chart.ahead(at, (zx, zy));
                (next.0 - at.0).atan2(next.1 - at.1)
            }
        };
        let stuck = stopped.is_some();
        act.extend(turn(turn_between(heading, way), &[]));
        act.push(StepInput { repeat: Repeat(if stuck { 30 } else { 40 }), ..StepInput::hold(&["w", "LeftShift"], 1) });
        self.doing = Doing::Running { to: way, from: at };
        act
    }

    /// One look, one answer. `told` replaces senses by the truth; `trace` writes what was sensed next to what was there.
    pub fn turn_of(&mut self, game: &mut Battle, senses: &mut dyn Senses, frame: &GameFrame, audio: &[i16], known: usize, told: Told, trace: bool) -> Result<super::Shown, String> {
        let signs = read_signs(frame);
        self.chart.read(frame);
        let mut sights = if told.people && told.things { Vec::new() } else { senses.look(frame) };
        for (on, kind) in [(told.people, SightKind::Person), (told.things, SightKind::Thing)] {
            if on {
                sights.retain(|s| s.kind != kind);
                sights.extend(told_sights(game, kind));
            }
        }
        let noises = if told.sounds { told_noises(&game.mixer.heard[known..]) } else { senses.listen(audio) };
        if trace {
            self.count(game, &signs, &sights, &noises, known);
        }
        let act = self.decide(&signs, &sights, &noises);
        let before = (game.player().x, game.player().z);
        let shown = game.act(&act)?;
        if let Doing::Running { to, .. } = self.doing {
            let me = game.player();
            let gone = (me.x - before.0) * to.sin() + (me.z - before.1) * to.cos();
            self.looks.ways.0 += u32::from(gone > 3.0);
            self.looks.ways.1 += 1;
        }
        Ok(shown)
    }

    fn count(&mut self, game: &Battle, signs: &Signs, sights: &[Sight], noises: &[Noise], known: usize) {
        let (me, scale) = (game.player(), game.config.size_m / MAP_PX as f32);
        let near = |a: Option<(f32, f32)>, x: f32, z: f32| a.is_some_and(|(p, q)| (p * scale - x).hypot(q * scale - z) < 3.0 * scale);
        let said = [
            signs.heading.is_some_and(|h| turn_between(h, me.yaw).abs() < 0.02),
            near(signs.place, me.x, me.z),
            near(signs.next_zone.map(|z| (z.0, z.1)), game.next_zone.x, game.next_zone.z),
            (signs.health - me.health).abs() < 1.5,
            signs.medkits == me.medkits,
            signs.mag == me.armed.then_some(me.mag),
        ];
        let part = |kind: SightKind| {
            let there = told_sights(game, kind);
            let sensed: Vec<Sight> = sights.iter().filter(|s| s.kind == kind).copied().collect();
            matched(&there, &sensed, same_sight)
        };
        let now = Looks {
            signs: (said.iter().filter(|s| **s).count() as u32, said.len() as u32),
            people: part(SightKind::Person),
            things: part(SightKind::Thing),
            sounds: matched(&told_noises(&game.mixer.heard[known..]), noises, same_noise),
            ways: (0, 0),
        };
        eprintln!(
            "[BATTLE LOOK] t{} signs {}/{} people {}/{} things {}/{} sounds {}/{}",
            game.step, now.signs.0, now.signs.1, now.people.0, now.people.1, now.things.0, now.things.1, now.sounds.0, now.sounds.1
        );
        for (all, one) in [(&mut self.looks.signs, now.signs), (&mut self.looks.people, now.people), (&mut self.looks.things, now.things), (&mut self.looks.sounds, now.sounds)] {
            all.0 += one.0;
            all.1 += one.1;
        }
    }
}

/// Plays a match on until it ends or `until` steps have gone.
pub fn play_on(game: &mut Battle, player: &mut Survivor, senses: &mut dyn Senses, until: u64, told: Told, trace: bool) -> Result<u32, String> {
    let (mut frame, mut audio, mut known, mut acts) = (game.frame(), Vec::new(), game.mixer.heard.len(), 0);
    while !game.over() && game.step < until {
        let now = game.mixer.heard.len();
        let shown = player.turn_of(game, senses, &frame, &audio, known, told, trace)?;
        (frame, audio, known, acts) = (shown.frame, shown.audio, now, acts + 1);
    }
    Ok(acts)
}

#[cfg(test)]
mod tests {
    use super::super::senses::Numb;
    use super::super::{check_act, BattleConfig};
    use super::*;

    fn play(seed: u64, told: Told) -> (Battle, Survivor) {
        let mut game = Battle::new(seed, BattleConfig { size_m: 300.0, bots: 20, first_wait_s: 30.0, voices: 0 });
        let mut player = Survivor::default();
        play_on(&mut game, &mut player, &mut Numb, u64::MAX, told, true).unwrap();
        (game, player)
    }

    #[test]
    fn being_told_everything_is_counted_as_all_right() {
        let (game, player) = play(2, Told { people: true, things: true, sounds: true });
        assert!(game.over());
        for (right, asked) in [player.looks.people, player.looks.things, player.looks.sounds] {
            assert_eq!(right, asked);
        }
        assert!(player.looks.signs.0 as f32 > 0.98 * player.looks.signs.1 as f32, "{:?}", player.looks.signs);
    }

    #[test]
    fn a_player_without_eyes_and_ears_has_everything_there_against_it() {
        let (_, player) = play(2, Told::default());
        assert_eq!((player.looks.people.0, player.looks.sounds.0), (0, 0));
        assert!(player.looks.people.1 > 0 && player.looks.sounds.1 > 0);
    }

    #[test]
    fn it_shoots_at_whom_it_sees_and_looks_where_it_hears() {
        let signs = Signs { heading: Some(1.0), place: Some((50.0, 50.0)), next_zone: Some((50.0, 50.0, 40.0)), health: 100.0, medkits: 0, can_pick: false, mag: Some(30), spare: 30 };
        let foe = Sight { kind: SightKind::Person, right: 0.3, up: -0.05 };
        let act = Survivor::default().decide(&signs, &[foe], &[]);
        check_act(&act).unwrap();
        assert!((act.iter().map(|s| s.dx).sum::<i32>() as f32 * RAD_PER_COUNT - 0.3).abs() < 1e-3);
        assert!(act.iter().map(|s| s.dy).sum::<i32>() > 0 && act.last().unwrap().presses("0"));
        let act = Survivor::default().decide(&signs, &[], &[Noise { shot: true, right: -2.0 }]);
        assert!((act.iter().map(|s| s.dx).sum::<i32>() as f32 * RAD_PER_COUNT + 2.0).abs() < 1e-3);
        let unarmed = Signs { mag: None, ..signs };
        assert!(Survivor::default().decide(&unarmed, &[foe], &[]).iter().all(|s| !s.presses("0")));
    }
}
