//! The match as the official game plays it, as far as that is known: it begins in a plane, `f` jumps out, a parachute opens by
//! itself, healing is a wheel that opens while a key is held, keys that do not move get lost beside Control and Alt, and
//! most bots go about their own business, so that a match lasts.
//!
//! Known (AUBG's documents, matches read frame by frame, guides; docs/battleground_frames.md of the benchmark repository): the plane,
//! `f`, `GraveAccent`, the lost keys, the falls, the zone's clock. **Assumed:** the plane's speed and height, how long the wheel is held,
//! and the island itself. docs/battleground_frames.md.

use super::figure::people::Aloft;
use super::moves::{soft, KNEES};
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
        let (parts, by) = (!without("no-parts"), |name: &str, much: f32| if without(name) { much } else { 0.0 });
        let kits = BattleConfig { two_guns: !without("one-gun"), parts, lamps: parts && !without("no-lamp"), dim_rooms: !without("bright-rooms"), dark: by("dusk", 0.5).max(by("night", 1.0)), ..Self::official_like() };
        BattleConfig { graded: without("graded"), lamps_draw_fire: !without("lamps-are-safe"), rooms: without("rooms"), official_screen: true, close: true, green: true, handling, arms_tire: handling && !without("fresh-arms"), legs_tire: !without("fresh-legs"), leans: !without("no-lean"), ..kits }.with_armour().with_eyes_and_ears()
    }
}

impl BattleConfig {
    /// Our own rules for a field at any hour, and not those of the official game: everything that is worn, lamps of houses, sights for the night, and drones
    /// and wires. Nobody sees himself from outside for nothing: only a drone shows him that.
    pub fn field() -> Self {
        BattleConfig { whole: !super::survivor::on_trial("fights-only"), inertia: !super::survivor::on_trial("no-inertia"), treads: !super::survivor::on_trial("one-tread"), furnished: !super::survivor::on_trial("bare-rooms"), pierces: !super::survivor::on_trial("walls-stop"), shakes: !super::survivor::on_trial("no-shock"), wire_cuts: !super::survivor::on_trial("tame-wire"), magazines: !super::survivor::on_trial("full-magazines"), unmarked: !super::survivor::on_trial("marks"), parts_fit: !super::survivor::on_trial("official-parts"), graded: true, detailed: true, faces_blurred: true, armbands: true, lamps_draw_fire: true, drones: true, rooms: true, eyes_come_back: true, eyewear: true, earwear: true, lamps_break: true, night_sights: true, body_camera: true, ..Self::official_close() }
    }
}

/// How far behind him and over him the picture is taken on the way down, with `close`: outside of the plane, in the free fall, under the canopy.
/// Assumed: public videos show him whole and the ground about him, nobody publishes metres.
const BEHIND: [(f32, f32); 3] = [(34.0, 8.0), (5.6, 1.1), (9.2, 1.7)];
/// He sees it no deeper than this from above: looked down farther only the picture tilts, or his canopy would hide what he looks at.
const FROM_ABOVE: f32 = 0.2;
/// Steps the canopy lies about after he came down.
const SINKS: u64 = 50;

/// What is only looked at on the way down. With `close`.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Descent {
    /// Where the plane is and which way it flies, also after he has left it, and when he left it.
    plane: Option<([f32; 3], f32)>,
    left_it: Option<u64>,
    /// 0 to 1: how far his head is down.
    dives: f32,
    landed: Option<u64>,
}

impl Battle {
    /// How he hangs in the air, for the picture; nothing on the ground and in the plane.
    pub(super) fn is_aloft(&self, i: usize) -> Option<Aloft> {
        let (air, descent) = self.air_of(i)?;
        match air.filter(|_| self.config.close)? {
            Air::Plane { .. } => None,
            Air::Falls => Some(Aloft::Falls(descent.dives)),
            Air::Chute { steps } => Some(Aloft::Hangs(soft(0.0, 26.0, steps as f32))),
        }
    }

    /// He sits in the plane and is not seen.
    pub(super) fn is_in_the_plane(&self, i: usize) -> bool {
        self.config.close && matches!(self.air_of(i), Some((Some(Air::Plane { .. }), _)))
    }

    /// The plane where it flies now.
    pub(super) fn flies_there(&self) -> Option<([f32; 3], f32)> {
        self.descent.plane.filter(|_| self.config.close)
    }

    /// How far his canopy has filled, and how far it has sunk to the ground.
    pub(super) fn canopy(&self, i: usize) -> Option<(f32, f32)> {
        if !self.config.close {
            return None;
        }
        let (air, descent) = self.air_of(i)?;
        match (air, descent.landed) {
            (Some(Air::Chute { steps }), _) => Some((soft(3.0, 48.0, steps as f32), 0.0)),
            (None, Some(at)) if self.step < at + SINKS => Some((1.0, soft(0.0, 34.0, (self.step - at) as f32))),
            _ => None,
        }
    }

    /// Where the picture is taken from on the way down: behind and over him, wherever he looks, also with his head turned aside. For some steps after he
    /// came down it is still on its way to its place behind his shoulder.
    pub(super) fn camera_aloft(&self, on_foot: impl Fn(&Self) -> [f32; 3]) -> Option<[f32; 3]> {
        // With a camera on his chest nobody sees himself from outside, here neither.
        if !self.config.close || self.config.body_camera {
            return None;
        }
        let mix = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let since = |at: Option<u64>| at.map_or(f32::INFINITY, |at| self.step.saturating_sub(at) as f32);
        let (stands, comes) = match self.air {
            Some(Air::Plane { .. }) => (BEHIND[0], 0.0),
            Some(Air::Falls) => (mix(BEHIND[0], BEHIND[1], soft(0.0, 30.0, since(self.descent.left_it))), 0.0),
            Some(Air::Chute { steps }) => (mix(BEHIND[1], BEHIND[2], soft(0.0, 60.0, steps as f32)), 0.0),
            None if since(self.descent.landed) < 24.0 => (BEHIND[2], soft(0.0, 24.0, since(self.descent.landed))),
            None => return None,
        };
        let me = self.player();
        let eye = [me.x, me.y + super::world::EYE[0], me.z];
        let yaw = self.looks() + std::f32::consts::PI;
        let up = self.looks_up().clamp(-FROM_ABOVE, FROM_ABOVE);
        let back = [yaw.sin() * up.cos(), -up.sin(), yaw.cos() * up.cos()];
        // Not into a house or a hill beside which he comes down.
        let free = if me.y - self.land.surface(me.x, me.z) < 40.0 { (self.first_block(eye, back, stands.0 + 0.3) - 0.3).max(0.0) } else { stands.0 };
        let at = [eye[0] + back[0] * free, eye[1] + back[1] * free + stands.1 * free / stands.0, eye[2] + back[2] * free];
        let at = [at[0], at[1].max(self.land.surface(at[0], at[2]) + 0.5), at[2]];
        if comes == 0.0 {
            return Some(at);
        }
        let to = on_foot(self);
        Some(std::array::from_fn(|k| at[k] + (to[k] - at[k]) * comes))
    }

    /// Sets the player into a plane that crosses the island near its middle.
    pub(super) fn board(&mut self) {
        let size = self.config.size_m;
        let (way, aside) = (self.rng.range_f32(-3.1, 3.1), self.rng.range_f32(-0.2, 0.2) * size);
        let half = size * 0.45;
        let f = &mut self.fighters[self.me];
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
        let me = &mut self.fighters[self.me];
        let (right, up) = (input.dx as f32 * RAD_PER_COUNT, -input.dy.clamp(-MAX_DY, MAX_DY) as f32 * RAD_PER_COUNT);
        // With the key for free look held only the look turns, all the way round; body and course stay, and let go it is before him again.
        let free = self.config.close && input.has("LeftAlt");
        if free {
            self.looks_aside = (self.looks_aside + right).clamp(-std::f32::consts::PI, std::f32::consts::PI);
            self.tilts_aside = (self.tilts_aside + up).clamp(-1.3 - me.pitch, 1.3 - me.pitch);
        } else {
            (self.looks_aside, self.tilts_aside) = (0.0, 0.0);
            me.yaw += right;
            me.pitch = (me.pitch + up).clamp(-1.3, 1.3);
        }
        self.tally.flight += 1;
        self.tally.flight_map += u32::from(self.map_open);
        self.tally.free_look += u32::from(free && !self.map_open);
        let edge = |v: f32| v.clamp(1.0, self.config.size_m - 1.0);
        match air {
            Air::Plane { way, steps, left } => {
                (me.x, me.z) = (edge(me.x + way.sin() * PLANE_M_PER_S * STEP_S), edge(me.z + way.cos() * PLANE_M_PER_S * STEP_S));
                let out = left == 0 || jumps && steps >= DOOR_STEPS;
                self.descent.plane = Some(([me.x, me.y, me.z], way));
                self.descent.left_it = out.then_some(self.step);
                self.air = Some(if out { Air::Falls } else { Air::Plane { way, steps: steps + 1, left: left - 1 } });
            }
            Air::Falls => {
                let down = if input.has("LeftShift") { 1.0f32 } else { 0.0 };
                self.descent.dives += (down - self.descent.dives).clamp(-0.07, 0.07);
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

    /// The plane flies on without him until nobody sees it any more.
    pub(super) fn plane_goes_on(&mut self) {
        if let Some((at, way)) = self.descent.plane.as_mut().filter(|_| !matches!(self.air, Some(Air::Plane { .. }))) {
            (at[0], at[2]) = (at[0] + way.sin() * PLANE_M_PER_S * STEP_S, at[2] + way.cos() * PLANE_M_PER_S * STEP_S);
        }
        if self.descent.left_it.is_some_and(|at| self.step > at + 300) {
            self.descent.plane = None;
        }
    }

    /// Beside a house it came down on, out of the water it fell into: the nearest place where one can stand.
    fn lands(&mut self) {
        let (x, z) = (self.fighters[self.me].x, self.fighters[self.me].z);
        let spots = (0..400).map(|k| (k as f32 * 2.4, k as f32 * 0.25)).map(|(a, r)| (x + a.sin() * r, z + a.cos() * r));
        let (x, z) = spots.into_iter().find(|(x, z)| self.free(*x, *z) && self.land.height(*x, *z) > 0.4).unwrap_or((x, z));
        let y = self.land.height(x, z);
        let f = &mut self.fighters[self.me];
        (f.x, f.y, f.z, f.pitch) = (x, y, z, f.pitch);
        f.stays_put();
        // The canopy lets him down at five metres a second, and his knees give way.
        self.comes_down(self.me, KNEES);
        self.air = None;
        self.descent.landed = Some(self.step);
        self.tilts_aside = 0.0;
        let far = |b: &super::world::Block| (x.clamp(b.lo[0], b.hi[0]) - x).hypot(z.clamp(b.lo[1], b.hi[1]) - z);
        let house = self.blocks.iter().filter(|b| b.solid == Solid::Roof).map(far).fold(f32::INFINITY, f32::min);
        (self.tally.landed, self.tally.lands_from_house) = (Some(self.step), house);
    }

    /// How many are left after each of `at` seconds when no player is there: whether the island is like the game it stands for.
    pub fn left_after(seed: u64, config: BattleConfig, at: &[u32]) -> Vec<u32> {
        let mut game = Battle::new(seed, BattleConfig { like: false, ..config });
        (game.config.like, game.fighters[game.me].alive, game.goes_on) = (config.like, false, true);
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

    /// Every step of a flight with these keys: where he is and where he looks.
    fn flight(game: &mut Battle, keys: &mut dyn FnMut(&Battle) -> StepInput) -> Vec<(u64, [f32; 3], f32, f32)> {
        let mut way = Vec::new();
        while game.aloft().is_some() {
            let input = keys(game);
            game.act_unseen(&[input]).unwrap();
            let me = game.player();
            way.push((game.step, [me.x, me.y, me.z], me.yaw, me.pitch));
        }
        way
    }

    #[test]
    fn he_comes_down_the_same_way_whoever_looks_and_free_look_turns_only_the_look() {
        let keys = |alt: bool| move |b: &Battle| {
            let s = b.step;
            let mut held = vec![];
            if s == 90 { held.push("f") }
            if s > 90 && s % 200 < 150 { held.push("w") }
            if s % 200 > 170 { held.push("LeftShift") }
            // He looks about for a while, and a turn of the body comes between.
            let free = alt && s > 120 && s % 60 < 30;
            if free { held.push("LeftAlt") }
            StepInput { dx: if free { 200 } else if s % 300 == 40 { 90 } else { 0 }, dy: if free { 40 } else { 0 }, ..StepInput::hold(&held, 1) }
        };
        for seed in 0..2 {
            let of = |config: BattleConfig| Battle::new(seed, BattleConfig { bots: 1, ..config });
            let mut plain = of(BattleConfig { official_screen: true, green: true, ..BattleConfig::official_like() });
            let before = flight(&mut plain, &mut keys(false));
            let mut close = of(BattleConfig::official_close());
            assert!(before == flight(&mut close, &mut keys(false)), "another way down");
            assert_eq!(plain.truth().landed_from_house_m, close.truth().landed_from_house_m);
            let mut free = of(BattleConfig::official_close());
            let (mut looked, mut shown) = (0, 0);
            let with = flight(&mut free, &mut |b| {
                let input = keys(true)(b);
                let me = b.player();
                if b.looks_aside != 0.0 {
                    looked += 1;
                    // The camera goes round him; the compass stays that of his body.
                    let (cam, way) = (b.camera(), b.looks());
                    let behind = (me.x - cam[0]).atan2(me.z - cam[2]);
                    assert!((me.x - cam[0]).hypot(me.z - cam[2]) < 1.0 || turn_between(way, behind).abs() < 0.02, "{way} {behind}");
                    if looked % 90 == 0 {
                        let said = read_signs(&b.frame());
                        assert!(said.heading.is_none_or(|h| turn_between(h, me.yaw).abs() < 0.02) && said.aloft.is_some());
                        shown += 1;
                    }
                }
                input
            });
            assert!(looked > 200 && shown > 2 && before == with, "the look turned his course");
            assert!((free.truth().free_look_s * 30.0 - looked as f32).abs() < 10.0 && (free.truth().flight_s * 30.0 - with.len() as f32).abs() < 1.0);
            assert!(free.tilts_aside == 0.0);
        }
        // By the rules before it the key does nothing in the air.
        let mut old = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_like() });
        let yaw = old.player().yaw;
        old.act_unseen(&[StepInput { dx: 100, ..StepInput::hold(&["LeftAlt"], 5) }]).unwrap();
        assert!((old.player().yaw - yaw - 500.0 * RAD_PER_COUNT).abs() < 1e-4 && old.looks_aside == 0.0 && old.camera() == old.player().eye());
    }

    #[test]
    fn he_sees_himself_from_behind_and_neither_he_nor_his_canopy_hides_the_middle_or_counts_as_somebody() {
        let mut game = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_close() });
        assert!(game.is_in_the_plane(0));
        game.act_unseen(&[StepInput::wait(70), StepInput::hold(&["f"], 1), StepInput::hold(&["w"], 40)]).unwrap();
        let mut asked = 0;
        for steps in [1, 300, 300, 60, 60, 60, 60, 60] {
            game.act_unseen(&[StepInput::hold(&["w"], steps)]).unwrap();
            let Some(high) = game.aloft() else { break };
            let (me, cam) = (game.player().clone(), game.camera());
            let far = [me.x - cam[0], me.y + 1.2 - cam[1], me.z - cam[2]].iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!((5.0..12.0).contains(&far) || high < 10.0, "{far} m behind at {high} m");
            let model = |b: &Battle| super::super::figure::people::somebody(b.seed, b.player(), 0, b.doing(0), [0.0; 2], 0.0);
            let turned = |v: [f32; 3]| { let (s, c) = me.yaw.sin_cos(); [v[0] * c - v[2] * s, v[1], v[0] * s + v[2] * c] };
            for pitch in [-1.2f32, -0.8, -0.4, -0.15, 0.0, 0.2] {
                let mut b = game.clone();
                b.fighters[0].pitch = pitch;
                let cam = b.camera();
                let (o, d) = (turned([cam[0] - me.x, cam[1] - me.y, cam[2] - me.z]), turned(super::super::world::heading(me.yaw, pitch)));
                let canopy = b.canopy(0).map(|(open, down)| super::super::figure::flight::canopy([0.0; 3], 0.0, b.seed, open, down, 0.01));
                assert!(model(&b).first(o, d).is_none() && canopy.is_none_or(|c| c.first(o, d).is_none()), "hidden at {high} m with the pitch {pitch}");
                asked += 1;
            }
            assert!(super::super::senses::people_shown(&game).is_empty());
        }
        assert!(asked > 20);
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
