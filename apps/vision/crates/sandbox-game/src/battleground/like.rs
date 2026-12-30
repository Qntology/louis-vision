//! The match as the official game plays it, as far as that is known: it begins in a plane, `f` jumps out, a parachute opens by
//! itself, healing is a wheel that opens while a key is held, keys that do not move get lost beside Control and Alt, and
//! most bots go about their own business, so that a match lasts.
//!
//! Known (AUBG's documents, matches read frame by frame, guides; docs/battleground_frames.md of the benchmark repository): the plane,
//! `f`, `GraveAccent`, the lost keys, the falls, the zone's clock. **Assumed:** the plane's speed and height, how long the wheel is held,
//! and the island itself. docs/battleground_frames.md.

use super::moves::KNEES;
use super::world::{turn_between, Battle, BattleConfig, Solid};
use super::{Level, StepInput, MAX_DY, RAD_PER_COUNT, STEPS_PER_S, STEP_S};

/// Nobody publishes how fast and how high the plane of Sanhok flies: 1,500 m is said of the bigger maps.
const PLANE_M_PER_S: f32 = 100.0;
const PLANE_HIGH: f32 = 1500.0;
/// Before this nobody can jump.
pub const DOOR_STEPS: u32 = 60;
/// Metres a second down and to the side: going along, held still, diving. The last was read off a match frame by frame (234 km/h).
const FALLS: [f32; 3] = [35.0, 50.0, 65.0];
pub const GLIDES: f32 = 33.9;
/// Metres above the ground at which the parachute opens by itself; it loses some more before it carries.
pub const OPENS_AT: f32 = 250.0;
const OPENING: u32 = 90;
/// Under the parachute: as it opens, straight down, going along, and just above the ground (read off the same match: 11 to 14, then 5).
const CHUTE_SINKS: [f32; 4] = [22.0, 14.0, 16.0, 5.0];
pub const CHUTE_GLIDES: f32 = 13.1;
/// Steps the wheel has to be held to begin healing.
pub const WHEEL_STEPS: u32 = 15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Air {
    Plane { way: f32, steps: u32, left: u32 },
    Falls,
    Chute { steps: u32 },
}

impl BattleConfig {
    /// The rules nearest to the official game.
    pub fn official_like() -> Self {
        BattleConfig { size_m: 4080.0, first_wait_s: 210.0, bots_play: Level::High, throwables: true, real: true, like: true, ..BattleConfig::default() }
    }

    /// The screen of the official benchmark, and what is on it drawn as near to the real thing as this program can.
    pub fn official_close() -> Self {
        let without = super::survivor::on_trial;
        let handling = !without("one-recoil");
        BattleConfig { official_screen: true, close: true, green: true, handling, arms_tire: handling && !without("fresh-arms"), legs_tire: !without("fresh-legs"), ..Self::official_like() }
    }
}

impl Battle {
    /// Sets the player into a plane that crosses the island near its middle.
    pub(super) fn board(&mut self) {
        let size = self.config.size_m;
        let (way, aside) = (self.rng.range_f32(-3.1, 3.1), self.rng.range_f32(-0.2, 0.2) * size);
        let half = size * 0.45;
        let f = &mut self.fighters[0];
        (f.x, f.z) = (size / 2.0 - way.sin() * half + way.cos() * aside, size / 2.0 - way.cos() * half - way.sin() * aside);
        (f.y, f.yaw) = (PLANE_HIGH, way);
        f.stays_put();
        self.air = Some(Air::Plane { way, steps: 0, left: (2.0 * half / PLANE_M_PER_S * STEPS_PER_S as f32) as u32 });
    }

    /// Metres above the ground, while it is in the air.
    pub fn aloft(&self) -> Option<f32> {
        let f = self.player();
        self.air.map(|_| (f.y - self.land.height(f.x, f.z).max(0.0)).max(0.0))
    }

    pub(super) fn fly_in(&mut self, input: &StepInput, air: Air) {
        self.turn_map(input);
        let jumps = self.pressed(input, "f");
        let me = &mut self.fighters[0];
        me.yaw += input.dx as f32 * RAD_PER_COUNT;
        me.pitch = (me.pitch - input.dy.clamp(-MAX_DY, MAX_DY) as f32 * RAD_PER_COUNT).clamp(-1.3, 1.3);
        let edge = |v: f32| v.clamp(1.0, self.config.size_m - 1.0);
        match air {
            Air::Plane { way, steps, left } => {
                (me.x, me.z) = (edge(me.x + way.sin() * PLANE_M_PER_S * STEP_S), edge(me.z + way.cos() * PLANE_M_PER_S * STEP_S));
                let out = left == 0 || jumps && steps >= DOOR_STEPS;
                self.air = Some(if out { Air::Falls } else { Air::Plane { way, steps: steps + 1, left: left - 1 } });
            }
            Air::Falls => {
                let along = input.has("w");
                let sinks = if input.has("LeftShift") { FALLS[2] } else if along { FALLS[0] } else { FALLS[1] };
                if along {
                    (me.x, me.z) = (edge(me.x + me.yaw.sin() * GLIDES * STEP_S), edge(me.z + me.yaw.cos() * GLIDES * STEP_S));
                }
                me.y -= sinks * STEP_S;
                if me.y - self.land.height(me.x, me.z).max(0.0) < OPENS_AT || jumps {
                    self.air = Some(Air::Chute { steps: 0 });
                }
            }
            Air::Chute { steps } => {
                let ground = self.land.height(me.x, me.z).max(0.0);
                let along = input.has("w");
                let sinks = if me.y - ground < 8.0 { CHUTE_SINKS[3] } else if steps < OPENING { CHUTE_SINKS[0] } else if along { CHUTE_SINKS[2] } else { CHUTE_SINKS[1] };
                if along {
                    (me.x, me.z) = (edge(me.x + me.yaw.sin() * CHUTE_GLIDES * STEP_S), edge(me.z + me.yaw.cos() * CHUTE_GLIDES * STEP_S));
                }
                me.y -= sinks * STEP_S;
                self.air = Some(Air::Chute { steps: steps + 1 });
                if me.y <= ground {
                    self.lands();
                }
            }
        }
    }

    /// Beside a house it came down on, out of the water it fell into: the nearest place where one can stand.
    fn lands(&mut self) {
        let (x, z) = (self.fighters[0].x, self.fighters[0].z);
        let spots = (0..400).map(|k| (k as f32 * 2.4, k as f32 * 0.25)).map(|(a, r)| (x + a.sin() * r, z + a.cos() * r));
        let (x, z) = spots.into_iter().find(|(x, z)| self.free(*x, *z) && self.land.height(*x, *z) > 0.4).unwrap_or((x, z));
        let y = self.land.height(x, z);
        let f = &mut self.fighters[0];
        (f.x, f.y, f.z, f.pitch) = (x, y, z, f.pitch);
        f.stays_put();
        // The canopy lets him down at five metres a second, and his knees give way.
        self.comes_down(0, KNEES);
        self.air = None;
        let far = |b: &super::world::Block| (x.clamp(b.lo[0], b.hi[0]) - x).hypot(z.clamp(b.lo[1], b.hi[1]) - z);
        let house = self.blocks.iter().filter(|b| b.solid == Solid::Roof).map(far).fold(f32::INFINITY, f32::min);
        (self.tally.landed, self.tally.lands_from_house) = (Some(self.step), house);
    }

    /// How many are left after each of `at` seconds when no player is there: whether the island is like the game it stands for.
    pub fn left_after(seed: u64, config: BattleConfig, at: &[u32]) -> Vec<u32> {
        let mut game = Battle::new(seed, BattleConfig { like: false, ..config });
        (game.config.like, game.fighters[0].alive, game.goes_on) = (config.like, false, true);
        at.iter()
            .map(|s| {
                while game.step < u64::from(s * STEPS_PER_S) && game.alive() > 1 {
                    game.advance(&StepInput::wait(1));
                    game.mixer.forget();
                }
                game.alive()
            })
            .collect()
    }
}

/// The way and the distance from one place to another.
pub fn way_to(from: (f32, f32), to: (f32, f32), yaw: f32) -> (f32, f32) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    (turn_between(yaw, dx.atan2(dy)), dx.hypot(dy))
}

#[cfg(test)]
mod tests {
    use super::super::player::read_signs;
    use super::super::senses::Numb;
    use super::super::survivor::{play_on, Survivor, Told};
    use super::*;
    use rayon::prelude::*;

    #[test]
    fn it_begins_in_a_plane_and_comes_down_where_it_steers() {
        let mut game = Battle::new(3, BattleConfig::official_like());
        assert!(game.aloft().is_some_and(|m| m > 1000.0));
        assert_eq!(read_signs(&game.frame()).aloft, game.aloft().map(|m| m.round() as u32));
        game.act(&[StepInput::wait(70), StepInput::hold(&["f"], 1)]).unwrap();
        let from = (game.player().x, game.player().z);
        for _ in 0..40 {
            if game.aloft().is_some() {
                game.act(&[StepInput::hold(&["w"], 60)]).unwrap();
            }
        }
        let me = game.player();
        assert!(game.aloft().is_none() && (me.x - from.0).hypot(me.z - from.1) > 500.0);
        assert!(read_signs(&game.frame()).aloft.is_none() && game.truth().landed_s.is_some());
    }

    #[test]
    fn as_many_are_left_as_public_numbers_let_one_expect() {
        // Of 258,743 bots of public matches 91 % are alive after ten minutes; the calm ones were not set to that. The board of AUBG shows a
        // middle place of 26 and 28 beside a middle survival of 822 and 888 s; the high ones come nearest.
        let left = |level| {
            let games: Vec<Vec<u32>> = (985_001..985_007).into_par_iter().map(|seed| Battle::left_after(seed, BattleConfig { bots_play: level, ..BattleConfig::official_like() }, &[600, 850])).collect();
            [0, 1].map(|k| games.iter().map(|g| g[k]).sum::<u32>() / games.len() as u32)
        };
        let (calm, high) = (left(Level::Calm), left(Level::High));
        assert!((85..=96).contains(&calm[0]) && (20..=45).contains(&high[1]), "{calm:?} {high:?}");
    }

    #[test]
    fn who_never_jumps_is_put_out_at_the_end() {
        let mut game = Battle::new(4, BattleConfig::official_like());
        for _ in 0..12 {
            game.act(&[StepInput::wait(300)]).unwrap();
        }
        assert!(game.aloft().is_none());
    }

    #[test]
    fn through_a_stream_it_reads_every_zone_and_does_not_stand_turning_the_map() {
        let (mut right, mut asked) = (0, 0);
        for seed in 0..3 {
            let mut game = Battle::new(970_100 + seed, BattleConfig { streamed: true, bots: 1, ..BattleConfig::official_like() });
            (game.map_open, game.air) = (true, None);
            // With a rifle in hand, as in every match: its rounds are drawn over the map.
            let me = &mut game.fighters[0];
            (me.armed, me.mag, me.spare) = (true, 30, 90);
            let mut before = None;
            for _ in 0..7 {
                let zone = super::super::player::read_zone(&game.frame(), before);
                before = zone;
                let part = game.config.size_m / super::super::player::GRID as f32;
                asked += 1;
                right += u32::from(zone.is_some_and(|z| (z.0 * part - game.next_zone.x).hypot(z.1 * part - game.next_zone.z) < 40.0));
                game.next_phase();
            }
        }
        assert!(right * 10 >= asked * 9, "{right} of {asked} zones");
        let all = Told { people: true, things: true, ways: true, sounds: true };
        let mut game = Battle::new(991_004, BattleConfig { streamed: true, ..BattleConfig::official_like() });
        let mut player = Survivor::of(&game.config);
        let acts = play_on(&mut game, &mut player, &mut Numb, 30 * 240, all, false).unwrap();
        assert!(acts < 700, "{acts} decisions in four minutes");
    }

    #[test]
    fn healing_wants_the_wheel_held_and_the_old_key_does_nothing() {
        let heals = |act: &[StepInput]| {
            let mut game = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_like() });
            game.air = None;
            
            (game.fighters[0].health, game.fighters[0].medkits) = (40.0, 1);
            game.act(act).unwrap();
            game.act(&[StepInput::wait(190)]).unwrap();
            game.player().medkits == 0
        };
        assert!(heals(&[StepInput::hold(&["GraveAccent"], WHEEL_STEPS + 1), StepInput::wait(1)]));
        assert!(!heals(&[StepInput::hold(&["GraveAccent"], 3), StepInput::wait(1)]) && !heals(&[StepInput::hold(&["7"], 30)]));
    }

    fn on_the_official_screen() -> Battle {
        let mut game = Battle::new(3, BattleConfig { bots: 1, official_screen: true, ..BattleConfig::official_like() });
        game.set_down(2040.0, 2040.0, 0.0);
        game
    }

    #[test]
    fn the_official_screen_is_as_wide_as_its_text_says_and_starts_behind_the_shoulder() {
        let mut game = on_the_official_screen();
        assert!(game.third && game.camera() != game.player().eye());
        game.third = false;
        // The edge 45 degrees away, and a standing person 18 points high at 50 m.
        let focal = game.focal();
        assert!((512.0f32 / focal - 1.0).abs() < 0.01 && (1.78 * focal / 50.0 - 18.0).abs() < 0.6, "{focal}");
        let eye = game.player().eye();
        let (x, _, _) = super::super::senses::pixel_of(&game, [eye[0] + 20.0, eye[1], eye[2] + 20.5]).unwrap();
        assert!((1005.0..1024.0).contains(&x), "{x}");
        // The rules before it are as they were.
        assert!((Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_like() }).focal() - super::super::view::focal()).abs() < 1e-3);
    }

    #[test]
    fn on_the_official_screen_seven_heals_and_the_wheel_wants_the_mouse() {
        let heals = |act: &[StepInput]| {
            let mut game = on_the_official_screen();
            (game.fighters[0].medkits, game.fighters[0].health) = (1, 40.0);
            game.act(act).unwrap();
            game.fighters[0].heal_left > 0
        };
        assert!(heals(&[StepInput::hold(&["7"], 2)]));
        assert!(!heals(&[StepInput::hold(&["7", "LeftControl"], 2)]), "a key beside control is lost");
        assert!(!heals(&[StepInput::hold(&["GraveAccent"], WHEEL_STEPS + 2), StepInput::wait(1)]), "nothing was picked");
        assert!(heals(&[StepInput::hold(&["GraveAccent"], WHEEL_STEPS), StepInput { dy: -60, ..StepInput::hold(&["GraveAccent"], 3) }, StepInput::wait(1)]));
    }

    #[test]
    fn a_grenade_is_taken_held_and_let_go() {
        let left = |act: &[StepInput]| {
            let mut game = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_like() });
            game.air = None;
            game.fighters[0].grenades = 1;
            game.act(act).unwrap();
            (game.player().grenades, game.flying.len())
        };
        let hold = |steps| StepInput { buttons: vec!["0".into()], repeat: super::super::Repeat(steps), ..Default::default() };
        assert_eq!(left(&[StepInput::hold(&["5"], 1), StepInput::wait(5), hold(6), StepInput::wait(20)]), (0, 1));
        assert_eq!(left(&[StepInput::hold(&["5"], 1), StepInput::wait(30)]), (1, 0), "the key alone throws nothing");
        assert_eq!(left(&[StepInput::hold(&["5"], 1), StepInput::wait(2), hold(40)]), (1, 0), "held it stays in the hand");
    }

    #[test]
    fn a_scope_is_black_first_and_a_single_shot_gun_wants_every_press() {
        let mut game = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_like() });
        game.air = None;
        let me = &mut game.fighters[0];
        (me.armed, me.gun, me.mag, me.spare, me.scope) = (true, 3, 10, 0, true);
        assert!(read_signs(&game.frame()).single);
        let aims = |steps| StepInput { buttons: vec!["1".into()], repeat: super::super::Repeat(steps), ..Default::default() };
        let middle = |f: &crate::render::GameFrame| f.pixel(512 + 60, 288 - 60);
        assert_eq!(middle(&game.act(&[aims(3)]).unwrap().frame), [22, 22, 24]);
        assert_ne!(middle(&game.act(&[aims(10)]).unwrap().frame), [22, 22, 24]);
        game.act(&[StepInput { buttons: vec!["0".into(), "1".into()], ..aims(20) }]).unwrap();
        assert_eq!(game.player().mag, 9, "held it fires once");
    }

    #[test]
    fn a_key_beside_control_is_lost() {
        let loads = |act: &[StepInput]| {
            let mut game = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_like() });
            game.air = None;
            (game.fighters[0].armed, game.fighters[0].mag, game.fighters[0].spare) = (true, 5, 30);
            game.act(act).unwrap();
            game.player().reload_left > 0
        };
        assert!(loads(&[StepInput::hold(&["r"], 1)]) && !loads(&[StepInput::hold(&["LeftControl", "r"], 1)]));
        assert!(!loads(&[StepInput::hold(&["LeftAlt"], 1), StepInput::hold(&["r"], 1)]), "nor in the step after it");
    }

    #[test]
    fn the_player_jumps_comes_down_by_a_house_and_finds_a_rifle() {
        let all = Told { people: true, things: true, ways: true, sounds: true };
        let (mut near, mut armed) = (0, 0);
        for seed in 0..8 {
            let mut game = Battle::new(970_000 + seed, BattleConfig::official_like());
            let mut player = Survivor::of(&game.config);
            play_on(&mut game, &mut player, &mut Numb, 30 * 200, all, false).unwrap();
            let truth = game.truth();
            near += u32::from(truth.landed_s.is_some() && truth.landed_from_house_m.is_some_and(|m| m < 25.0));
            armed += u32::from(truth.rifle_s.is_some());
        }
        assert!(near >= 6 && armed >= 5, "{near} came down by a house, {armed} found a rifle, of 8");
    }
}
