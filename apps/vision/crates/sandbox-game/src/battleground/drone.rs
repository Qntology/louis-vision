//! A small drone with a camera, the only way to see oneself and the ground from outside where the rules give everybody a camera on the chest
//! ([`BattleConfig::field`]). Who flies it has its box in both hands and not his rifle, stands where he stood, and sees what the drone sees; his ears stay
//! where he is.
//!
//! The camera goes round a point: the mouse turns it about that point and tips it from level to straight down, the wheel draws it nearer and farther, the keys
//! of the feet carry the point over the ground. The drone has to fly to where the camera is to be, so it comes later than the hand. It hums, is seen, can be
//! shot down, runs out of battery and out of reach, and with a wire it carries something to let fall ([`super::tripwire`]).
//!
//! Known: small ones with a camera are heard with 52 to 65 dB at ten metres and lose 6 for every doubling, so that they sink into a quiet field at 50 to 90 m.
//! Everything else here is our own and assumed.

use serde::Serialize;

use super::bots::Known;
use super::kit::{Find, Lying};
use super::night_sights;
use super::sound::SoundKind;
use super::world::{turn_between, Battle, Flying, LootKind};
use super::{StepInput, RAD_PER_COUNT, STEPS_PER_S, STEP_S};

/// Cameras: 0 shows what bare eyes would see, the others are those of the sights for the night, 1 to 6.
pub const CAMERAS: u8 = 7;
/// How often one lies in a house, by its camera.
const OFTEN: [f32; CAMERAS as usize] = [0.07, 0.03, 0.02, 0.015, 0.008, 0.012, 0.008];

/// The key that takes the box in the hands and puts it away.
pub const KEY: &str = "4";
/// Steps the hands need for that.
pub const HANDS_FULL: u32 = 24;
/// Metres a second over the ground, up and down; with something under it; how fast it gets there; home by itself.
pub const FAST: f32 = 13.0;
const CLIMBS: f32 = 5.0;
const LOADED: f32 = 0.7;
const GATHERS: f32 = 9.0;
/// How hard it answers to what is missing of its speed, how long it takes to lean over, and what the air takes. Assumed for one of a kilogram.
const ANSWERS: f32 = 9.0;
const LEANS_S: f32 = 0.10;
const DRAG: f32 = 0.022;
/// The wind of its own turns: it stands off so far from what is solid.
const STANDS_OFF: f32 = 0.45;
/// How far from the point the camera may be, and where it begins.
const NEAR_M: f32 = 4.0;
/// In rooms, where the rules have them ([`BattleConfig::rooms`]): through a door and from corner to corner.
const IN_A_ROOM: (f32, f32) = (0.35, 1.0);
/// The point goes as slowly as from so far when the camera is nearer: with the pace of before it overshot a door by more than the door is wide.
pub const SLOWEST_AS_FROM: f32 = 2.5;
const FAR_M: f32 = 60.0;
/// And so near it comes by itself when something would stand between.
const NEAREST_M: f32 = 1.4;
/// Where there is not so much room it is asked for in so many steps up to straight over the point.
const STEEPER: u32 = 12;
const BEGINS: (f32, f32) = (9.0, 0.6);
/// From level to straight down.
const LEVEL: f32 = 0.09;
/// The point goes over the ground so fast, by how far the camera is from it.
pub const CARRIED: f32 = 1.1;
/// Farther from him than this its picture tears, and farther than the second it comes back by itself.
const FAINT_M: f32 = 220.0;
const REACH_M: f32 = 280.0;
/// Higher over the ground it does not go.
const HIGHEST_M: f32 = 70.0;
pub const LASTS: u32 = 150 * STEPS_PER_S;
const COMES_HOME_AT: u32 = 20 * STEPS_PER_S;
/// What a round has to meet, and how many it bears by their harm.
pub const HALF: [f32; 3] = [0.17, 0.07, 0.17];
const HEALTH: f32 = 30.0;
/// One hum begins every so many steps; each is a little longer.
const HUMS: u64 = 6;
/// Bots hear it from so far, by how well they hear, and see it from so far by day against the sky.
const HEARD_M: f32 = 70.0;
const SEEN_M: f32 = 55.0;
/// How often it may be on the way home for nothing before it gives up.
const LOST_AFTER: u32 = 25 * STEPS_PER_S;

/// Of all this what somebody carries.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pack {
    /// Its camera and one; 0: he has none with him.
    pub drone: u8,
    /// Steps its battery lasts.
    pub left: u32,
    pub wires: u8,
    /// What hangs under it.
    pub load: Option<LootKind>,
    /// Its box is in his hands and its picture before his eyes.
    pub flies: bool,
    /// The picture of the drone that follows him is before his eyes (drone_follow.rs).
    pub shows: bool,
    /// He hangs something under it, or lays a wire: which, and for how many steps still.
    pub(super) work: Option<(super::tripwire::Work, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Goes {
    Flies,
    /// Behind him, by itself.
    Follows,
    /// To him who sent it, by itself.
    Home(u32),
    Falls,
}

#[derive(Clone, Copy, Debug)]
pub struct Drone {
    pub by: usize,
    pub camera: u8,
    pub at: [f32; 3],
    pub speed: [f32; 3],
    /// What its blades push it with just now, metres in a second each second: it leans that way, and it takes them a while to turn it round.
    pub pulls: [f32; 3],
    /// The point its camera goes round, from which side, how steeply it looks down on it and from how far.
    pub about: [f32; 3],
    pub round: f32,
    pub steep: f32,
    pub far: f32,
    pub left: u32,
    pub health: f32,
    pub goes: Goes,
    pub load: Option<LootKind>,
    pub follow: super::drone_follow::Follow,
}

impl Drone {
    /// Where its camera looks: the way over the ground, and up (down is less than 0).
    pub fn gaze(&self) -> (f32, f32) {
        let to = [0, 1, 2].map(|k| self.about[k] - self.at[k]);
        let flat = to[0].hypot(to[2]);
        // Straight over the point the way it came by is the only one there is.
        let way = if flat < 0.3 { self.round } else { to[0].atan2(to[2]) };
        (way, to[1].atan2(flat).clamp(-std::f32::consts::FRAC_PI_2, 0.3))
    }

    /// Where it has to be for the picture that is asked of it.
    fn wanted(&self) -> [f32; 3] {
        let (flat, up) = (self.far * self.steep.cos(), self.far * self.steep.sin());
        [self.about[0] - self.round.sin() * flat, self.about[1] + up, self.about[2] - self.round.cos() * flat]
    }

    pub fn is_whole(&self) -> bool {
        self.goes != Goes::Falls
    }
}

/// Where a ray meets it within `reach`.
pub fn meets(d: &Drone, o: [f32; 3], way: [f32; 3], reach: f32) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, reach);
    for k in 0..3 {
        let (lo, hi) = (d.at[k] - HALF[k], d.at[k] + HALF[k]);
        if way[k].abs() < 1e-9 {
            if o[k] < lo || o[k] > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - o[k]) / way[k], (hi - o[k]) / way[k]);
        (near, far) = (near.max(a.min(b)), far.min(a.max(b)));
    }
    (near <= far).then_some(near)
}

impl Battle {
    /// The one he flies now.
    pub fn flown_by(&self, i: usize) -> Option<&Drone> {
        self.drones.iter().find(|d| d.by == i && d.goes == Goes::Flies && self.fighters[i].kit.pack.flies)
    }

    /// Whether the picture of the player comes from a drone.
    pub fn sees_from_above(&self) -> Option<&Drone> {
        self.flown_by(self.me).or_else(|| self.follower().filter(|_| self.player().kit.pack.shows))
    }

    /// Whether the eyes of the player make anything out on the screen of the box: not in the white of a stun grenade or what is thick of its veil, nor with a
    /// lamp full in them.
    pub(super) fn sees_his_screen(&self) -> bool {
        let f = self.player();
        f.blind == 0 && f.kit.dazzled <= 0.8 && !self.is_veiled(self.me, 0.0)
    }

    /// Lays drones and wires out, with dice of their own.
    pub(super) fn strews_drones(&mut self) {
        if !self.config.drones {
            return;
        }
        let mut dice = sandbox_world::rng::Rng::new(self.seed ^ 0x6472_6f6e_65);
        let houses = self.houses.clone();
        for h in houses.iter() {
            let all = OFTEN.iter().enumerate().map(|(k, much)| (Find::Drone { camera: k as u8, left: 100 }, *much)).chain([(Find::Wire, super::tripwire::OFTEN), (Find::Wire, super::tripwire::OFTEN)]);
            for (what, much) in all.collect::<Vec<_>>() {
                let (lies, x, z) = (dice.next_f32() < much, dice.range_f32(h.lo[0] + 1.2, h.hi[0] - 1.2), dice.range_f32(h.lo[1] + 1.2, h.hi[1] - 1.2));
                if lies {
                    self.lying.push(Lying { what, at: [x, self.land.surface(x, z), z], taken: false });
                }
            }
        }
    }

    /// Takes one up; the one he had stays there. While his is in the air he has no room for another.
    pub(super) fn takes_drone(&mut self, i: usize, camera: u8, left: u8) -> bool {
        if !self.config.drones || self.drones.iter().any(|d| d.by == i && d.is_whole()) {
            return false;
        }
        self.lays_drone_down(i);
        let p = &mut self.fighters[i].kit.pack;
        (p.drone, p.left) = (camera + 1, LASTS * u32::from(left) / 100);
        true
    }

    fn lays_drone_down(&mut self, i: usize) {
        let p = self.fighters[i].kit.pack;
        if p.drone > 0 {
            self.drops(i, Find::Drone { camera: p.drone - 1, left: (p.left * 100 / LASTS).min(100) as u8 });
            // What hung under it goes back to him.
            let f = &mut self.fighters[i];
            if let Some(kind) = f.kit.pack.load.take() {
                f.gets(kind);
                f.kit.pack.wires += 1;
            }
            f.kit.pack.drone = 0;
        }
    }

    /// Who fell leaves it, and what he had in the air comes down.
    pub(super) fn leaves_pack(&mut self, i: usize) {
        if !self.config.drones {
            return;
        }
        self.lays_drone_down(i);
        (0..self.fighters[i].kit.pack.wires.min(3)).for_each(|_| self.drops(i, Find::Wire));
        self.fighters[i].kit.pack = Pack::default();
        self.drones.iter_mut().filter(|d| d.by == i).for_each(|d| d.goes = Goes::Falls);
    }

    /// Whether his hands are free to take the box: on his feet, and at nothing else.
    fn may_fly(&self, i: usize) -> bool {
        let f = &self.fighters[i];
        f.alive && !f.swims && f.kit.change == 0 && f.heal_left == 0 && f.throw_left == 0 && f.kit.pack.work.is_none() && !self.is_in_the_air(i) && self.drives_of(i).is_none()
    }

    /// The box in his hands, and the drone out of them; or the box away, and it comes home by itself.
    pub(super) fn takes_the_box(&mut self, i: usize) -> bool {
        if self.fighters[i].kit.pack.flies {
            self.puts_the_box_away(i);
            return true;
        }
        let out = self.drones.iter().position(|d| d.by == i && d.is_whole());
        let p = self.fighters[i].kit.pack;
        // One side has one in the air at a time.
        if out.is_none() && self.drones.iter().any(|d| d.is_whole() && d.by != i && !self.are_foes(i, d.by)) {
            return false;
        }
        if !self.config.drones || !self.may_fly(i) || out.is_none() && (p.drone == 0 || p.left < 5 * STEPS_PER_S) {
            return false;
        }
        let f = &mut self.fighters[i];
        (f.kit.pack.flies, f.kit.change, f.reload_left, f.kit.lamp_on) = (true, HANDS_FULL, 0, false);
        if let Some(d) = out {
            self.drones[d].goes = Goes::Flies;
            return true;
        }
        let (yaw, eye) = (f.yaw, f.eye());
        let before = (self.first_solid(eye, [yaw.sin(), 0.0, yaw.cos()], 1.3) - 0.5).clamp(0.0, 0.8);
        let f = &mut self.fighters[i];
        let d = Drone {
            by: i, camera: p.drone - 1, at: [eye[0] + yaw.sin() * before, eye[1] + 0.1, eye[2] + yaw.cos() * before], speed: [0.0; 3], pulls: [0.0; 3],
            about: [f.x, f.y + 1.2, f.z], round: yaw, steep: BEGINS.1, far: BEGINS.0, left: p.left, health: HEALTH, goes: Goes::Flies, load: f.kit.pack.load.take(), follow: Default::default(),
        };
        (f.kit.pack.drone, f.kit.pack.left) = (0, 0);
        self.drones.push(d);
        true
    }

    fn puts_the_box_away(&mut self, i: usize) {
        let kit = &mut self.fighters[i].kit;
        (kit.pack.flies, kit.change) = (false, HANDS_FULL);
        self.drones.iter_mut().filter(|d| d.by == i && d.goes == Goes::Flies).for_each(|d| d.goes = Goes::Home(0));
    }

    /// What the keys and the mouse do while the box is in his hands. True: they do nothing else.
    pub(super) fn flies_the_drone(&mut self, input: &StepInput) -> bool {
        if !self.config.drones {
            return false;
        }
        if self.pressed(input, KEY) && self.takes_the_box(self.me) {
            return true;
        }
        if !self.fighters[self.me].kit.pack.flies {
            return false;
        }
        let f = &mut self.fighters[self.me];
        (f.moving, f.kit.pack.work) = (false, None);
        (self.aiming, self.sights, self.shouldered, self.right_for, self.looks_aside, self.to_throw, self.pin_out) = (false, false, false, 0, 0.0, None, false);
        self.turn_map(input);
        let by = self.me;
        // Till the rifle is away the box does nothing.
        if self.fighters[by].kit.change > 0 {
            return true;
        }
        let shot = input.presses("0") && !self.shot_held;
        self.shot_held = input.presses("0");
        let Some(k) = self.drones.iter().position(|d| d.by == by && d.goes == Goes::Flies) else {
            self.puts_the_box_away(by);
            return true;
        };
        if shot {
            self.lets_fall(k);
        }
        let ground = self.land.surface(self.drones[k].about[0], self.drones[k].about[2]);
        let size = self.config.size_m;
        let d = &mut self.drones[k];
        d.round = turn_between(0.0, d.round + input.dx as f32 * RAD_PER_COUNT);
        d.steep = (d.steep + input.dy as f32 * RAD_PER_COUNT).clamp(LEVEL, std::f32::consts::FRAC_PI_2);
        d.far = (d.far * [1.08, 1.0, 1.0 / 1.08][(input.scroll.clamp(-1, 1) + 1) as usize]).clamp(if self.config.rooms { IN_A_ROOM.1 } else { NEAR_M }, FAR_M);
        let along = f32::from(input.has("w")) - f32::from(input.has("s"));
        let aside = f32::from(input.has("d")) - f32::from(input.has("a"));
        if along != 0.0 || aside != 0.0 {
            // Farther off the ground goes by more slowly in the picture.
            let much = (CARRIED * d.far.max(if self.config.rooms { SLOWEST_AS_FROM } else { 8.0 }) * if input.has("LeftShift") { 1.6 } else { 1.0 }).min(FAST) * STEP_S / along.hypot(aside);
            let (s, c) = d.round.sin_cos();
            d.about[0] = (d.about[0] + (s * along + c * aside) * much).clamp(1.0, size - 1.0);
            d.about[2] = (d.about[2] + (c * along - s * aside) * much).clamp(1.0, size - 1.0);
        }
        // Over the ground there; up and down with the keys, as to see into an upper window.
        let up = f32::from(input.has("Space")) - f32::from(input.has("c"));
        let over = (d.about[1] - ground).clamp(0.0, 12.0) + up * 3.0 * STEP_S;
        let to = self.land.surface(self.drones[k].about[0], self.drones[k].about[2]) + over.clamp(0.0, 12.0);
        self.drones[k].about[1] = to;
        true
    }

    /// What hangs under it falls, and the wire that held it draws the pin.
    fn lets_fall(&mut self, k: usize) {
        let d = &mut self.drones[k];
        let Some(kind) = d.load.take() else { return };
        let (at, speed, by) = ([d.at[0], d.at[1] - 0.25, d.at[2]], d.speed, d.by);
        self.sound(SoundKind::Pin, usize::MAX, at);
        self.flying.push(Flying { kind, at, speed, left: super::tripwire::burns(kind), by, touched: false, flown: 0 });
        self.tally.dropped += 1;
    }

    /// One step of them all.
    pub(super) fn drones_go_on(&mut self) {
        if self.drones.is_empty() {
            return;
        }
        let mut drones = std::mem::take(&mut self.drones);
        drones.retain_mut(|d| self.goes_on(d));
        self.drones = drones;
    }

    fn goes_on(&mut self, d: &mut Drone) -> bool {
        if d.goes == Goes::Falls {
            d.speed[1] -= 9.8 * STEP_S;
            (0..3).for_each(|k| d.at[k] += d.speed[k] * STEP_S);
            let ground = self.lies_at(d.at[0], d.at[2], d.at[1]) + 0.06;
            if d.at[1] > ground && !self.stands_in_something(d.at) {
                return true;
            }
            d.at[1] = d.at[1].max(ground);
            self.sound(SoundKind::Crack, usize::MAX, d.at);
            self.wrecks.push(d.at);
            return false;
        }
        d.left = d.left.saturating_sub(if d.load.is_some() { 2 } else { 1 });
        let f = &self.fighters[d.by];
        let (home, flies) = ([f.x, f.y + 1.5, f.z], f.kit.pack.flies);
        let away = (d.at[0] - home[0]).hypot(d.at[2] - home[2]);
        if d.left == 0 {
            d.goes = Goes::Falls;
            self.loses_it(d.by);
            return true;
        }
        if d.goes == Goes::Flies && (d.left < COMES_HOME_AT || away > REACH_M || !flies) {
            d.goes = Goes::Home(0);
            self.loses_it(d.by);
        }
        if d.goes == Goes::Follows && (d.left < COMES_HOME_AT || away > REACH_M || !self.fighters[d.by].alive) {
            d.goes = Goes::Home(0);
        }
        if d.goes != Goes::Follows && !flies {
            self.fighters[d.by].kit.pack.shows = false;
        }
        let to = match &mut d.goes {
            Goes::Home(since) => {
                *since += 1;
                if (0..3).map(|k| (d.at[k] - home[k]).powi(2)).sum::<f32>() < 1.4f32.powi(2) {
                    let (camera, left, load) = (d.camera, d.left, d.load);
                    let f = &mut self.fighters[d.by];
                    if f.kit.pack.drone > 0 {
                        return false;
                    }
                    (f.kit.pack.drone, f.kit.pack.left, f.kit.pack.load) = (camera + 1, left, load);
                    return false;
                }
                if *since > LOST_AFTER {
                    d.goes = Goes::Falls;
                    return true;
                }
                // High over everything until it is there.
                if away > 4.0 { [home[0], self.land.surface(d.at[0], d.at[2]).max(home[1]) + if away > 25.0 { 16.0 } else { 4.0 }, home[2]] } else { home }
            }
            Goes::Follows => self.follows_him(d),
            _ => {
                // What stands between the point and the camera would hide it: then it comes nearer, before that.
                let long = d.far.max(0.1);
                let by = |steep: f32| {
                    let to = Drone { steep, ..*d }.wanted();
                    let way = [0, 1, 2].map(|k| (to[k] - d.about[k]) / long);
                    (way, (self.first_solid(d.about, way, long + STANDS_OFF) - STANDS_OFF).min(long))
                };
                // Where that is too near it goes up, no steeper than it must, and looks down past what is at his back. Under a low roof it comes as near as it has to.
                let first = by(d.steep);
                let least = NEAREST_M.min(long);
                let (way, free) = if first.1 >= least { first } else {
                    (1..=STEEPER).map(|k| by(d.steep + (std::f32::consts::FRAC_PI_2 - d.steep) * k as f32 / STEEPER as f32)).find(|w| w.1 >= least).unwrap_or(first)
                };
                self.off_the_walls([0, 1, 2].map(|k| d.about[k] + way[k] * free.max(0.1)))
            }
        };
        self.flies_to_there(d, to);
        if (self.step + d.by as u64) % HUMS == 0 {
            self.sound(SoundKind::Rotor, usize::MAX, d.at);
        }
        true
    }

    /// How near to something solid it may hang.
    fn hangs_off(&self) -> f32 {
        if self.config.rooms { IN_A_ROOM.0 } else { STANDS_OFF }
    }

    /// The place nearest to this one where it has room to hang: pressed against a wall it would climb that.
    fn off_the_walls(&self, mut at: [f32; 3]) -> [f32; 3] {
        let off = self.hangs_off();
        for way in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]] {
            let free = self.first_solid(at, way, off);
            if free < off {
                (at[0], at[2]) = (at[0] - way[0] * (off - free), at[2] - way[2] * (off - free));
            }
        }
        at
    }

    /// Its picture is gone, and he takes his rifle again.
    fn loses_it(&mut self, by: usize) {
        let kit = &mut self.fighters[by].kit;
        if kit.pack.flies {
            (kit.pack.flies, kit.change) = (false, HANDS_FULL);
        }
    }

    fn flies_to_there(&self, d: &mut Drone, to: [f32; 3]) {
        let part = if d.load.is_some() { LOADED } else { 1.0 };
        // Who follows somebody is quick to be there, or it would be metres behind him.
        let haste = if d.goes == Goes::Follows { 3.4 } else { 2.2 };
        let mut want = [0, 1, 2].map(|k| (to[k] - d.at[k]) * haste);
        if d.goes == Goes::Follows {
            let goes = self.fighters[d.by].trail_speed(self.step);
            (want[0], want[2]) = (want[0] + goes[0], want[2] + goes[1]);
        }
        let flat = want[0].hypot(want[2]);
        if flat > FAST * part {
            (want[0], want[2]) = (want[0] * FAST * part / flat, want[2] * FAST * part / flat);
        }
        want[1] = want[1].clamp(-CLIMBS, CLIMBS * part);
        let most = GATHERS * part * STEP_S;
        // Slow and near to where it goes, as in a doorway, it is flown with small leans and answers at once.
        let slow = 1.0 - ((want[0].hypot(want[2]) - 1.5) / 3.0).clamp(0.0, 1.0);
        let (answers, leans) = (ANSWERS * (1.0 + slow), LEANS_S * (1.0 - 0.6 * slow));
        for k in 0..3 {
            if self.config.inertia && !super::survivor::on_trial("stiff-drone") {
                // It has to lean before it can push: what it pushes with follows what it should, and so it comes a little late and runs a little over.
                let should = ((want[k] - d.speed[k]) * answers).clamp(-GATHERS * part, GATHERS * part);
                d.pulls[k] += (should - d.pulls[k]) * (STEP_S / leans).min(1.0);
                // And the air holds it back, the more the faster it goes.
                d.speed[k] += (d.pulls[k] - DRAG * d.speed[k] * d.speed[k].abs()) * STEP_S;
            } else {
                d.speed[k] += (want[k] - d.speed[k]).clamp(-most, most);
            }
        }
        // Along a wall it slides, and over a roof it climbs.
        for k in [1, 0, 2] {
            let by = d.speed[k] * STEP_S;
            let mut way = [0.0; 3];
            way[k] = by.signum();
            let off = self.hangs_off();
            let free = self.first_solid(d.at, way, by.abs() + off) - off;
            if free < by.abs() - 1e-3 {
                d.at[k] += way[k] * free.max(0.0);
                (d.speed[k], d.pulls[k]) = (0.0, 0.0);
                if k != 1 && to[k] != d.at[k] {
                    d.speed[1] = d.speed[1].max(2.0);
                }
            } else {
                d.at[k] += by;
            }
        }
        let ground = self.land.surface(d.at[0], d.at[2]);
        let size = self.config.size_m;
        d.at = [d.at[0].clamp(0.5, size - 0.5), d.at[1].clamp(ground + 0.5, ground + HIGHEST_M), d.at[2].clamp(0.5, size - 0.5)];
    }

    /// A round goes from `o` so far along `way`: the first drone it meets, and where. Nobody hits the one he has just let go of his hands.
    pub(super) fn drone_in_the_way(&self, o: [f32; 3], way: [f32; 3], reach: f32) -> Option<(usize, f32)> {
        self.drones.iter().enumerate().filter(|(_, d)| d.is_whole()).filter_map(|(k, d)| meets(d, o, way, reach).map(|t| (k, t))).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    pub(super) fn strikes_drone(&mut self, k: usize, by: usize, harm: f32) {
        let d = &mut self.drones[k];
        d.health -= harm;
        if d.health > 0.0 {
            return;
        }
        d.goes = Goes::Falls;
        let (at, whose) = (d.at, d.by);
        self.sound(SoundKind::Crack, usize::MAX, at);
        self.loses_it(whose);
        self.tally.drones_lost += u32::from(whose == self.me);
        self.in_his_seat(by, |b| b.tally.drones_shot += 1);
    }

    /// A blast near by takes it down as well.
    pub(super) fn blast_meets_drones(&mut self, at: [f32; 3], by: usize) {
        for k in 0..self.drones.len() {
            let d = &self.drones[k];
            let far = (0..3).map(|i| (d.at[i] - at[i]).powi(2)).sum::<f32>().sqrt();
            if d.is_whole() && far < 6.0 && !self.blocked(at, d.at) {
                self.strikes_drone(k, by, 60.0 * (1.0 - far / 7.0));
            }
        }
    }

    /// How torn its picture is by how far off it is: 0 whole, 1 nothing but noise.
    pub fn picture_tears(&self, d: &Drone) -> f32 {
        let f = &self.fighters[d.by];
        ((d.at[0] - f.x).hypot(d.at[2] - f.z) - FAINT_M).max(0.0) / (REACH_M - FAINT_M)
    }

    /// The drone of a foe that a bot has over it: heard by its hum, and seen against the sky if nothing is between; at night only near by, or lit.
    pub(super) fn drone_over(&self, i: usize, hears: f32) -> Option<(usize, f32, bool)> {
        let f = &self.fighters[i];
        let eye = f.eye();
        self.drones.iter().enumerate().filter(|(_, d)| d.is_whole() && self.is_foe(i, d.by)).filter_map(|(k, d)| {
            let far = (0..3).map(|n| (d.at[n] - eye[n]).powi(2)).sum::<f32>().sqrt();
            let light = self.light_at(d.at);
            let sees = far < SEEN_M * (0.25 + 0.75 * super::lamp::soft(0.1, 0.5, light)) && f.blind == 0 && f.kit.dazzled < 0.3 && !self.blocked(eye, d.at) && !self.smoked(eye, d.at);
            (far < HEARD_M * hears).then_some((k, far, sees))
        }).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// He who sent it stands where it comes out of and goes back to: whoever sees it near him knows.
    pub(super) fn drone_shows_its_owner(&self, k: usize) -> Option<Known> {
        let d = &self.drones[k];
        let f = &self.fighters[d.by];
        ((d.at[0] - f.x).hypot(d.at[2] - f.z) < 8.0 && f.alive).then_some(Known { who: d.by, at: (f.x, f.z), step: self.step, seen: false })
    }
}

/// What the box says of the drone in the air, over its picture: battery in hundredths, metres to him, metres over the ground, and what hangs under it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Says {
    pub left: u32,
    pub away: u32,
    pub high: u32,
    pub load: bool,
}

impl Battle {
    pub fn box_says(&self) -> Option<Says> {
        let d = self.sees_from_above()?;
        let f = self.player();
        Some(Says { left: (d.left * 100).div_ceil(LASTS), away: (d.at[0] - f.x).hypot(d.at[2] - f.z).round() as u32, high: (d.at[1] - self.land.surface(d.at[0], d.at[2])).round() as u32, load: d.load.is_some() })
    }

    /// The camera as the painter of pictures from above wants it: where it is, its way, how far it looks up, and its kind.
    pub fn eye_in_the_air(&self) -> Option<([f32; 3], f32, f32, u8)> {
        let d = self.sees_from_above()?;
        let (way, up) = d.gaze();
        debug_assert!(d.camera == 0 || night_sights::lasts(d.camera) > 0);
        Some((d.at, way, up, d.camera))
    }
}

#[cfg(test)]
mod tests {
    use super::super::BattleConfig;
    use super::*;

    fn plain() -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 600.0, bots: 2, like: false, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green, b.air) = (true, true, None, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        b.stand(0, (300.0, 300.0), 0);
        b.stand(1, (300.0, 330.0), 0);
        b.stand(2, (20.0, 20.0), 0);
        for f in b.fighters.iter_mut() {
            (f.armed, f.mag, f.spare, f.yaw) = (true, 30, 90, 0.0);
            f.stays_put();
        }
        b.fighters[1].alive = false;
        (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (1, LASTS);
        b
    }

    fn up(b: &mut Battle) {
        b.act_unseen(&[StepInput::hold(&[KEY], 1), StepInput::wait(HANDS_FULL + 60)]).unwrap();
        assert!(b.sees_from_above().is_some());
    }

    #[test]
    fn who_flies_it_has_no_rifle_in_his_hands_and_gets_it_back() {
        let mut b = plain();
        up(&mut b);
        let mag = b.player().mag;
        b.act_unseen(&[StepInput { buttons: vec!["0".into()], ..StepInput::hold(&["w"], 30) }]).unwrap();
        assert!(b.player().mag == mag && (b.player().z - 300.0).abs() < 0.01, "neither shot nor step");
        b.act_unseen(&[StepInput::hold(&[KEY], 1), StepInput::wait(2)]).unwrap();
        assert!(b.sees_from_above().is_none() && b.drones[0].goes == Goes::Home(3), "{:?}", b.drones);
        b.act_unseen(&[StepInput::wait(240)]).unwrap();
        assert!(b.drones.is_empty() && b.player().kit.pack.drone == 1, "it came home");
        b.act_unseen(&[StepInput { buttons: vec!["0".into()], ..StepInput::wait(6) }]).unwrap();
        assert!(b.player().mag < mag);
    }

    #[test]
    fn a_side_has_one_in_the_air_and_the_other_side_its_own() {
        let mut b = plain();
        b.fighters[1].alive = true;
        for i in [1, 2] {
            (b.fighters[i].kit.pack.drone, b.fighters[i].kit.pack.left) = (1, LASTS);
        }
        (b.fighters[0].side, b.fighters[1].side) = (1, 1);
        assert!(b.takes_the_box(0) && !b.takes_the_box(1) && b.takes_the_box(2), "{:?}", b.drones);
        // When the first is down the second may.
        b.strikes_drone(0, 2, 99.0);
        assert!(b.takes_the_box(1));
    }

    #[test]
    fn its_camera_goes_round_a_point_and_tips_to_straight_down() {
        let mut b = plain();
        up(&mut b);
        let looks_at_him = |b: &Battle| {
            let d = b.sees_from_above().unwrap();
            let ((way, tilt), to) = (d.gaze(), [0, 1, 2].map(|k| d.about[k] - d.at[k]));
            let far = to.iter().map(|v| v * v).sum::<f32>().sqrt();
            let is = super::super::world::heading(way, tilt);
            (0..3).map(|k| is[k] * to[k] / far).sum::<f32>()
        };
        assert!(looks_at_him(&b) > 0.99);
        let before = b.sees_from_above().unwrap().at;
        // A quarter round, and then up over him.
        let quarter = (std::f32::consts::FRAC_PI_2 / RAD_PER_COUNT / 30.0) as i32;
        b.act_unseen(&[StepInput { dx: quarter, ..StepInput::wait(30) }, StepInput::wait(120)]).unwrap();
        let d = *b.sees_from_above().unwrap();
        assert!((d.at[0] - before[0]).abs() > 4.0 && looks_at_him(&b) > 0.99, "{before:?} {:?} {}", d.at, looks_at_him(&b));
        b.act_unseen(&[StepInput { dy: quarter, ..StepInput::wait(30) }, StepInput::wait(120)]).unwrap();
        let d = *b.sees_from_above().unwrap();
        assert!((d.at[0] - 300.0).hypot(d.at[2] - 300.0) < 0.6 && d.gaze().1 < -1.4, "over him: {:?} {:?}", d.at, d.gaze());
        // Farther with the wheel, and on over the ground with the keys.
        b.act_unseen(&[StepInput { scroll: -1, ..StepInput::wait(12) }, StepInput::hold(&["w"], 60), StepInput::wait(150)]).unwrap();
        let on = *b.sees_from_above().unwrap();
        assert!(on.at[1] > d.at[1] + 5.0 && (on.at[0] - 300.0).hypot(on.at[2] - 300.0) > 8.0, "{:?}", on.at);
    }

    #[test]
    fn a_house_at_his_back_does_not_come_between_him_and_his_picture() {
        let mut b = plain();
        b.sets_up(vec![super::super::world::Block { lo: [290.0, 290.0], hi: [310.0, 296.0], y: [-1.0, 7.0], solid: super::super::world::Solid::Wall }]);
        (b.fighters[0].y, b.fighters[1].alive) = (b.land.height(300.0, 300.0), false);
        up(&mut b);
        for _ in 0..6 {
            b.act_unseen(&[StepInput { dx: 20, ..StepInput::wait(20) }, StepInput::wait(70)]).unwrap();
            let d = b.sees_from_above().unwrap();
            assert!(!b.blocked(d.at, d.about), "{:?} looks at {:?}", d.at, d.about);
        }
    }

    #[test]
    fn with_a_wall_right_behind_him_it_looks_down_on_him_and_not_over_the_roof() {
        for gap in [0.4, 0.5, 0.9, 1.6] {
            let mut b = plain();
            b.sets_up(vec![super::super::world::Block { lo: [290.0, 290.0], hi: [310.0, 300.0 - gap], y: [-1.0, 7.0], solid: super::super::world::Solid::Wall }]);
            (b.fighters[0].y, b.fighters[1].alive) = (b.land.height(300.0, 300.0), false);
            up(&mut b);
            b.act_unseen(&[StepInput::wait(200)]).unwrap();
            let d = b.sees_from_above().unwrap();
            let far = (0..3).map(|k| (d.at[k] - d.about[k]).powi(2)).sum::<f32>().sqrt();
            assert!(!b.blocked(d.at, d.about) && d.at[1] < 6.0 && far > 1.0, "{gap}: {:?} looks at {:?}", d.at, d.about);
        }
    }

    #[test]
    fn who_is_blinded_sees_nothing_on_the_screen_of_his_box() {
        use super::super::survivor::rooms_drone::told_from_above;
        let mut b = plain();
        b.stand(1, (300.0, 303.0), 0);
        b.fighters[1].alive = true;
        b.fighters[1].stays_put();
        b.fighters[1].mag = 0;
        up(&mut b);
        (b.fighters[0].blind, b.fighters[0].kit.dazed) = (0, Default::default());
        let told = |b: &Battle| (super::super::senses::people_shown(b).len(), told_from_above(b).map(|p| p.len()));
        assert!(told(&b).0 > 0 && told(&b).1 == Some(1), "{:?}", told(&b));
        let clear = b.frame();
        b.stuns(0, 5.0);
        assert!(b.fighters[0].blind > 0 && told(&b) == (0, Some(0)));
        let white = b.frame();
        assert!((200..500).step_by(20).all(|y| white.pixel(600, y).iter().all(|v| *v > 240)) && super::super::drone_signs::read_box(&white).is_some());
        // And then bit by bit, as everywhere else.
        b.fighters[0].blind = 0;
        let light = |f: &crate::render::GameFrame| f.rgb.iter().map(|v| f64::from(*v)).sum::<f64>() / f.rgb.len() as f64;
        assert!(light(&b.frame()) > light(&clear) + 20.0 && told(&b) == (0, Some(0)));
        // Dark glasses are before that screen as well.
        b.fighters[0].kit.dazed = Default::default();
        b.fighters[0].kit.gear.before = super::super::wear::Before::Shades;
        assert!(light(&b.frame()) < light(&clear) * 0.7);
    }

    #[test]
    fn a_round_brings_it_down_and_he_has_his_rifle_and_no_drone() {
        let mut b = plain();
        up(&mut b);
        let at = b.sees_from_above().unwrap().at;
        let from = [at[0] + 20.0, at[1], at[2]];
        for _ in 0..2 {
            b.bullets.push(super::super::real::Bullet::leaves(2, from, [-1.0, 0.0, 0.0], super::super::real::GUNS[0]));
            b.act_unseen(&[StepInput::wait(3)]).unwrap();
        }
        assert!(b.sees_from_above().is_none() && b.drones.iter().all(|d| !d.is_whole()), "{:?}", b.drones);
        b.act_unseen(&[StepInput::wait(90)]).unwrap();
        assert!(b.drones.is_empty() && b.wrecks.len() == 1 && b.player().kit.pack.drone == 0 && !b.player().kit.pack.flies);
    }

    #[test]
    fn it_is_heard_near_by_and_not_from_afar() {
        let hums = |far: f32| {
            let mut b = plain();
            up(&mut b);
            b.fighters[0].z -= far;
            b.fighters[0].kit.pack.flies = true;
            b.mixer.heard.clear();
            (0..30).for_each(|_| { b.advance(&StepInput::wait(1)); let mut a = Vec::new(); b.mix(&mut a); });
            b.mixer.heard.iter().filter(|h| h.kind == SoundKind::Rotor && !h.own).map(|h| h.level).fold(0.0, f32::max)
        };
        let (near, middle, far) = (hums(0.0), hums(45.0), hums(150.0));
        assert!(near > middle * 2.0 && middle > 0.0 && far == 0.0, "{near} {middle} {far}");
    }

    #[test]
    fn it_does_not_fly_through_walls_and_comes_home_when_its_battery_is_low() {
        let mut b = plain();
        b.sets_up(vec![super::super::world::Block { lo: [290.0, 312.0], hi: [310.0, 313.0], y: [-1.0, 9.0], solid: super::super::world::Solid::Wall }]);
        (b.fighters[0].y, b.fighters[1].alive) = (b.land.height(300.0, 300.0), false);
        up(&mut b);
        for _ in 0..200 {
            b.act_unseen(&[StepInput::hold(&["w"], 1)]).unwrap();
            let at = b.drones[0].at;
            assert!(!((290.0..310.0).contains(&at[0]) && (312.0..313.0).contains(&at[2]) && at[1] < 9.0), "inside of the wall: {at:?}");
        }
        b.drones[0].left = COMES_HOME_AT + 2;
        b.act_unseen(&[StepInput::wait(4)]).unwrap();
        assert!(matches!(b.drones[0].goes, Goes::Home(_)) && !b.player().kit.pack.flies);
        b.act_unseen(&[StepInput::wait(250), StepInput::wait(50)]).unwrap();
        b.act_unseen(&[StepInput::wait(200)]).unwrap();
        assert!(b.drones.is_empty() && b.player().kit.pack.drone == 1, "{:?}", b.drones);
    }

    #[test]
    fn those_who_know_how_shoot_it_down_near_by_and_hardly_from_far_or_in_the_dark() {
        let shot = |far: f32, dark: f32| {
            (0..12u64).filter(|seed| {
                let mut b = plain();
                b.config.dark = dark;
                b.other_dice(*seed);
                up(&mut b);
                b.stand(1, (300.0, 300.0 + far), 0);
                b.stand(0, (300.0, 200.0), 0);
                let f = &mut b.fighters[1];
                (f.alive, f.yaw, f.mind.level, f.mind.habits) = (true, std::f32::consts::PI, super::super::Level::High, super::super::Level::High.habits());
                f.stays_put();
                // It hangs there, and he who flies it is far away.
                b.drones[0].about = [300.0, b.fighters[0].y + 1.0, 300.0];
                b.drones[0].steep = 1.5;
                (b.drones[0].far, b.drones[0].at) = (16.0, [300.0, b.fighters[0].y + 17.0, 300.0]);
                (0..240).for_each(|_| b.advance(&StepInput::wait(1)));
                b.drones.is_empty() || !b.drones[0].is_whole()
            }).count()
        };
        let (near, far, night) = (shot(14.0, 0.0), shot(75.0, 0.0), shot(30.0, 1.0));
        println!("shot down in eight seconds: {near} of 12 near by, {far} from 75 m, {night} at night");
        assert!(near >= 7 && far == 0 && night <= 3, "{near} {far} {night}");
    }

    #[test]
    fn where_the_rules_have_none_nothing_lies_about_and_the_key_does_nothing() {
        let mut b = Battle::new(9, BattleConfig { bots: 3, size_m: 800.0, ..BattleConfig::official_close() });
        assert!(!b.lying.iter().any(|l| matches!(l.what, Find::Drone { .. } | Find::Wire)));
        b.air = None;
        b.act_unseen(&[StepInput::hold(&[KEY], 2)]).unwrap();
        assert!(b.drones.is_empty() && !b.player().kit.pack.flies);
        let f = Battle::new(9, BattleConfig { bots: 3, ..BattleConfig::field() });
        let of = |w: fn(&Find) -> bool| f.lying.iter().filter(|l| w(&l.what)).count() as f32 / f.houses.len() as f32;
        let (drones, wires) = (of(|w| matches!(w, Find::Drone { .. })), of(|w| matches!(w, Find::Wire)));
        assert!((0.08..0.26).contains(&drones) && (0.15..0.6).contains(&wires), "{drones} {wires} to a house");
    }
}
