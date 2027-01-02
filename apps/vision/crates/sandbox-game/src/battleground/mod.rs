//! `battleground`: one player against bots on an island whose safe zone shrinks.
//!
//! The player gets what a person at a screen gets and nothing else: a 1024x576 picture and 32 kHz stereo sound
//! ([`Shown`]). It answers with keys, buttons and mouse counts per step of 1/30 s ([`StepInput`]). Those are the public
//! input and output formats of the AUBG benchmark, so a player that plays here can be asked to play there.
//! What is really there ([`Battle::truth`], [`sound::Heard`]) is for scoring and teaching, never for the player.
//!
//! This is our own small game. It holds no picture, sound, map or number taken from another game, and it cannot
//! connect to one. It leaves out the flight and the parachute, vehicles, and upper floors.

pub mod advice;
pub mod air_drills;
pub mod areas;
pub mod armour;
pub mod armour_drills;
pub mod bag;
pub mod arms;
#[cfg(test)]
mod at_his_feet;
pub mod bodycam;
mod bodycam_arms;
pub mod armband;
pub mod maps;
pub mod outdoor_things;
mod room_net;
pub mod galleria_things;
pub mod heavy_things;
pub mod street_things;
pub mod vehicles;
pub mod wall_things;
pub mod works_things;
pub mod yard_things;
#[cfg(test)]
mod things_look;
mod undercroft;
mod station_things;
mod foundry_things;
mod foundry_works;
mod galleria;
mod garrison;
mod border_corridor;
mod civic_grid;
pub mod throw_plans;
pub mod through_walls;
mod shaken;
mod barbed;
mod standing;
pub mod magazines;
mod mosaic;
pub mod bodycam_eyes;
mod falling_light;
mod fine_ground;
mod fine_leaves;
pub mod island_eyes;
pub mod kicks;
pub mod fitting;
pub mod fly;
pub mod kit;
pub mod kit_signs;
pub mod lamp;
mod lamplight;
pub mod drone;
pub mod drone_depth;
pub mod drone_follow;
pub mod glare_sense;
pub mod drone_signs;
pub mod tripwire;
pub mod night_drills;
pub(crate) mod home_chests;
pub(crate) mod furniture;
mod props;
pub mod railings;
mod room_things;
pub mod ground_sense;
pub mod momentum;
pub(crate) mod own_body;
pub mod own_kit;
pub mod body;
pub mod bots;
pub mod dazed;
pub mod cars;
pub mod cover_drills;
pub mod cover_sense;
mod climb;
pub mod doors;
pub mod drills;
pub mod figure;
pub mod follow_sight;
pub mod foundry;
pub mod ear_wear_drills;
pub mod ears;
pub mod earwear;
mod fall_in;
pub mod from_air;
pub mod night_sights;
pub mod onsets;
pub mod outdoors;
pub mod soils;
pub mod rooms;
pub mod room_drills;
pub mod rounds;
#[cfg(test)]
mod golden;
#[cfg(test)]
mod detail_is_only_a_look;
pub mod green;
pub mod crew;
pub mod crossed_views;
mod crowd;
pub mod ear_drills;
pub mod gun_drills;
pub mod hearing;
pub mod took;
pub mod grade;
pub mod house_lamps;
pub mod houses;
pub mod land;
pub mod look;
pub mod map_from_above;
pub mod moves;
pub mod lean;
pub mod legs;
pub mod lifts;
pub mod like;
pub mod plants;
pub mod player;
pub mod quick_eye;
pub mod raid;
pub mod raid_player;
pub mod raid_signs;
mod second_look;
pub mod real;
pub mod seats;
pub mod senses;
pub mod shades;
pub mod sound;
pub mod squad;
pub mod survivor;
pub mod tactics;
pub mod video;
pub mod view;
pub mod wares;
pub mod way_in;
pub mod ways;
pub mod wear;
pub mod wear_drills;
pub mod world;

use serde::{Deserialize, Serialize};

pub use bots::{Habits, Level};
pub use raid::Mode;
pub use sound::{Floor, Heard, SoundKind, AUDIO_RATE};
pub use view::{FRAME_H, FRAME_W};
pub use world::{Battle, BattleConfig, BattleTruth, DeathCause};

use crate::render::GameFrame;

pub const STEPS_PER_S: u32 = 30;
pub const STEP_S: f32 = 1.0 / STEPS_PER_S as f32;
pub const MOST_STEPS: u32 = 300;
pub const MOST_ENTRIES: usize = 200;
pub const MAX_DX: i32 = 512;
pub const MAX_DY: i32 = 128;
/// 2,000 counts turn the view 90 degrees.
pub const RAD_PER_COUNT: f32 = std::f32::consts::FRAC_PI_2 / 2000.0;

/// The names a step may hold, as they are published.
pub const KEYS: [&str; 45] = [
    "Space", "1", "2", "3", "4", "a", "d", "e", "f", "q", "w", "s", "z", "DownArrow", "UpArrow", "LeftArrow", "RightArrow", "LeftShift",
    "RightShift", "LeftControl", "LeftAlt", "c", "x", "r", "g", "v", "Tab", "5", "0", "6", "7", "8", "9", "m", "b", "t", "GraveAccent",
    "Semicolon", "Apostrophe", "Escape", "Minus", "Equal", "CapsLock", "i", "h",
];

/// Two more, only where the rules know of drones (drone_follow.rs): never by the published rules, which have none.
pub const FIELD_KEYS: [&str; 4] = [drone_follow::KEY, drone_follow::SHOWS, survivor::asks::CALLS, survivor::asks::ANSWERS];

/// What is held for `repeat` steps.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct StepInput {
    pub keys: Vec<String>,
    /// `"0"` fires, `"1"` aims.
    pub buttons: Vec<String>,
    pub dx: i32,
    pub dy: i32,
    pub scroll: i32,
    pub repeat: Repeat,
}

/// At least one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Repeat(pub u32);

impl Default for Repeat {
    fn default() -> Self {
        Repeat(1)
    }
}

impl StepInput {
    pub fn wait(steps: u32) -> Self {
        StepInput { repeat: Repeat(steps), ..Default::default() }
    }

    pub fn hold(keys: &[&str], steps: u32) -> Self {
        StepInput { keys: keys.iter().map(|k| k.to_string()).collect(), repeat: Repeat(steps), ..Default::default() }
    }

    pub fn has(&self, key: &str) -> bool {
        self.keys.iter().any(|k| k == key)
    }

    pub fn presses(&self, button: &str) -> bool {
        self.buttons.iter().any(|b| b == button)
    }
}

fn twice(names: &[String]) -> bool {
    names.iter().enumerate().any(|(i, name)| names[..i].contains(name))
}

/// Refused as a whole, never clipped: a player must not learn a move the official benchmark would refuse.
pub fn check_act(chunk: &[StepInput]) -> Result<u32, String> {
    check_act_by(chunk, false)
}

/// The same by the rules of a match: with drones there are two keys more.
pub fn check_act_by(chunk: &[StepInput], drones: bool) -> Result<u32, String> {
    if chunk.is_empty() || chunk.len() > MOST_ENTRIES {
        return Err(format!("an act has 1..{MOST_ENTRIES} entries, not {}", chunk.len()));
    }
    let mut steps = 0u64;
    for (i, e) in chunk.iter().enumerate() {
        if let Some(key) = e.keys.iter().find(|k| !KEYS.contains(&k.as_str()) && !(drones && FIELD_KEYS.contains(&k.as_str()))) {
            return Err(format!("chunk[{i}]: unknown key '{key}'"));
        }
        if let Some(button) = e.buttons.iter().find(|b| !["0", "1", "2"].contains(&b.as_str())) {
            return Err(format!("chunk[{i}]: unknown button '{button}'"));
        }
        if twice(&e.keys) || twice(&e.buttons) {
            return Err(format!("chunk[{i}]: a key or a button is named twice"));
        }
        if ["Escape", "Semicolon"].iter().any(|k| e.has(k)) {
            return Err(format!("chunk[{i}]: that key leaves the game for a menu"));
        }
        if e.has("LeftAlt") && ["Tab", "Escape", "Space"].iter().any(|k| e.has(k)) || e.has("LeftControl") && e.has("Escape") {
            return Err(format!("chunk[{i}]: a system shortcut"));
        }
        if e.dx.unsigned_abs() > MAX_DX as u32 || e.dy.unsigned_abs() > MAX_DY as u32 {
            return Err(format!("chunk[{i}]: the mouse moves at most {MAX_DX} and {MAX_DY} counts in a step"));
        }
        if !(-1..=1).contains(&e.scroll) || e.repeat.0 == 0 {
            return Err(format!("chunk[{i}]: scroll is -1..1 and repeat at least 1"));
        }
        steps += u64::from(e.repeat.0);
    }
    if steps > u64::from(MOST_STEPS) {
        return Err(format!("an act lasts at most {MOST_STEPS} steps, not {steps}"));
    }
    Ok(steps as u32)
}

/// All a player gets.
#[derive(Clone, Debug)]
pub struct Shown {
    pub step: u64,
    pub frame: GameFrame,
    /// Interleaved left and right since the last frame.
    pub audio: Vec<i16>,
    pub over: bool,
}

/// The last place that still gets the points beside it.
const PLACE_POINTS: [(u32, u32); 11] = [(2, 10), (4, 9), (5, 8), (7, 7), (14, 6), (20, 5), (27, 4), (33, 3), (47, 2), (53, 1), (100, 0)];

/// 0 to 10 points for the final place. A kill is one more point each.
pub fn placement_points(place: u32) -> u32 {
    PLACE_POINTS.iter().find(|(last, _)| place <= *last).map_or(0, |(_, points)| *points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_act_is_refused_whole_and_never_clipped() {
        assert_eq!(check_act(&[StepInput::hold(&["w", "LeftShift"], 40), StepInput { dx: 512, dy: -128, ..Default::default() }]), Ok(41));
        for bad in [
            StepInput { dx: 513, ..Default::default() },
            StepInput { dy: -129, ..Default::default() },
            StepInput::hold(&["LeftAlt", "Tab"], 1),
            StepInput::hold(&["LeftWin"], 1),
            StepInput::hold(&["w", "w"], 1),
            StepInput::hold(&["Escape"], 1),
            StepInput::hold(&["Semicolon"], 1),
            StepInput { buttons: vec!["0".into(), "0".into()], ..Default::default() },
            StepInput::hold(&["W"], 1),
            StepInput::wait(0),
            StepInput::wait(301),
            StepInput { buttons: vec!["3".into()], ..Default::default() },
        ] {
            assert!(check_act(&[bad.clone()]).is_err(), "{bad:?}");
        }
        assert!(check_act(&[]).is_err());
    }

    #[test]
    fn a_step_is_read_as_the_wire_writes_it() {
        let chunk: Vec<StepInput> = serde_json::from_str(r#"[{"keys":["w"],"repeat":40},{"dx":300,"repeat":3},{"buttons":["0"]}]"#).unwrap();
        assert_eq!(check_act(&chunk), Ok(44));
        assert!(serde_json::from_str::<Vec<StepInput>>(r#"[{"key":"w"}]"#).is_err());
    }

    #[test]
    fn places_earn_what_the_table_says() {
        let said = [(1, 10), (2, 10), (3, 9), (5, 8), (6, 7), (8, 6), (14, 6), (15, 5), (21, 4), (28, 3), (34, 2), (48, 1), (54, 0), (100, 0)];
        for (place, points) in said {
            assert_eq!(placement_points(place), points, "place {place}");
        }
    }
}
