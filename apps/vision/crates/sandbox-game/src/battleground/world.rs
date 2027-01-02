//! The island, the fighters on it and the rules, 30 steps a second.

use std::sync::Arc;

use sandbox_world::rng::Rng;
use serde::{Deserialize, Serialize};

use super::real;
use super::bots::{Habits, Level, Mind, PEACEFUL};
use super::cars::Car;
use super::like::Air;
use super::land::{Cover, Land, WATER};
use super::moves::{Landing, Vault};
use super::rooms::House;
use super::sound::{Mixer, SoundKind};
use super::view::View;
use super::{check_act_by, placement_points, Shown, StepInput, RAD_PER_COUNT, STEPS_PER_S, STEP_S};

pub const EYE: [f32; 3] = [1.62, 1.05, 0.35];
pub const TALL: [f32; 3] = [1.78, 1.2, 0.5];
pub const BODY_R: f32 = 0.3;
/// How deep the feet of a swimmer hang.
const SWIMS_LOW: f32 = 1.35;
pub const HEAD_H: f32 = 0.27;
const SPEED: [f32; 3] = [4.3, 2.4, 0.9];
const SPRINT: f32 = 6.2;
const WALK_SLOWLY: f32 = 1.9;
const SWIM: f32 = 1.8;
/// Steeper than this nobody climbs.
const TOO_STEEP: f32 = 1.3;
const MAG: u32 = 30;
const SHOT_EVERY: u32 = 3;
/// Steps from the pin to the throw, and from the pin to the burst.
const THROW_AFTER: u32 = 18;
const FUSE: u32 = 135;
const BLAST_M: f32 = 9.0;
/// By the published rules: five seconds, begun as it leaves the hand unless it is held on to with the pin out.
const REAL_FUSE: u32 = real::FUSE_STEPS;
/// Steps from the button that is let go to the hand that opens.
pub(super) const THROWN_IN: u32 = 12;
/// A stun grenade bursts 0.7 s after it first touched anything, or at the end of its fuse (update 6.2).
pub(super) const STUN_AFTER_TOUCH: u32 = 21;
/// Read frame by frame from three standing throws in the training place of the PC version, landing after 3.0 to 3.3 s at about 45 m
/// (docs of the benchmark harness, battleground_frames.md): 19 to 22 m/s at 9.8 m/s², and it leaves the hand 14 to 20 degrees above the look.
pub(super) const REAL_THROW: (f32, f32) = (20.5, 0.30);
const THROW: (f32, f32) = (17.0, 0.35);
/// The part of its own speed over the ground a throw takes along: from the 55 to 60 m the same people name for a throw in a run. Assumed.
const TAKES_ALONG: f32 = 0.65;
/// Harm by metres. One site has the table; that it ends at ten metres is what the game says, how it gets there is assumed.
const BLAST: [(f32, f32); 7] = [(0.0, 500.0), (1.0, 386.0), (2.0, 271.0), (3.0, 157.0), (5.0, 85.0), (7.5, 60.0), (10.0, 0.0)];

pub(super) fn blast_at(far: f32) -> f32 {
    BLAST.windows(2).find(|w| far <= w[1].0).map_or(0.0, |w| w[0].1 + (w[1].1 - w[0].1) * (far - w[0].0) / (w[1].0 - w[0].0))
}
/// The player's view rises with every shot and has to be brought down again.
pub(super) const TRAIL: usize = 16;
const KICK: f32 = 0.0045;
/// How far rounds stray from the hip, at the shoulder and through the sights. Public tables name a part for each of the three, but none could be
/// read: that at the shoulder is assumed to lie between the others.
pub(super) const STRAYS: [f32; 3] = [0.012, 0.006, 0.002];
/// How much farther rounds stray, standing, crouched and lying; and how much the rifle climbs. The numbers of the M416 in the old data of the game as
/// the wiki keeps it (pubg.fandom.com, M416: spread crouched 0.50, lying 0.20, walking 2.00, running 5.00; recoil 0.80 and 0.60).
/// Only by the rules of `close`: matches by the older ones stay what they were. The bots always stand, and how they miss is their level.
pub(super) const STEADY: [f32; 3] = [1.0, 0.5, 0.2];
const CLIMBS: [f32; 3] = [1.0, 0.8, 0.6];
pub(super) const WALKING: f32 = 2.0;
pub(super) const RUNNING: f32 = 5.0;
/// How far behind the place of his head the feet of somebody lie.
const LIES_TO: f32 = -1.4;
/// A right button let go within so many steps was a tap.
const TAP: u32 = 6;
/// Steps until the sights are up: 0.27 s of a public video (battleground_frames.md, 4).
pub(super) const SIGHTS_UP: u32 = 8;
/// So many steps after a round leaves and grass hide nobody from who looks there. Assumed.
const GIVEN_AWAY: u64 = 45;
const RELOAD_STEPS: u32 = 66;
const HEAL_STEPS: u32 = 120;
const BODY_DAMAGE: f32 = 34.0;
/// So high a step one gets up on, and from so high one falls.
const STEP_UP: f32 = 0.5;
const FALLS_FROM: f32 = 0.6;
const VAULT_STEPS: u32 = 24;
/// Metres a second at which one still lands unhurt. Assumed: nobody publishes it.
const UNHURT: f32 = 9.0;
/// A body lies there for 45 seconds, its box for good. Players say 30 to 60 seconds; nobody publishes it: assumed.
pub const BODY_LIES_STEPS: u64 = 45 * STEPS_PER_S as u64;
const HEAD_TIMES: f32 = 2.2;
pub(super) const CELL: f32 = 8.0;
/// Side of the square that the open map shows when it was drawn nearer.
pub const MAP_NEAR_M: f32 = 1020.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BattleConfig {
    /// Side of the square island in metres.
    pub size_m: f32,
    pub bots: u32,
    /// Seconds until the zone first shrinks. Every later wait and shrink follows from it.
    pub first_wait_s: f32,
    /// Which family of made voices sounds: 0 to learn from, 1 to ask whether that was learned by heart.
    #[serde(default)]
    pub voices: u32,
    /// How well the bots play.
    #[serde(default)]
    pub bots_play: Level,
    /// Smoke and stun grenades lie about too, and more of the others.
    #[serde(default)]
    pub throwables: bool,
    /// Bullets, wounds, armour, loading, healing, feet and the zone by the published numbers (real.rs), as far as they are known.
    #[serde(default)]
    pub real: bool,
    /// It begins in a plane, with the official keys (like.rs).
    #[serde(default)]
    pub like: bool,
    /// The picture comes as a video stream leaves it (video.rs).
    #[serde(default)]
    pub streamed: bool,
    /// Two of five houses have a second storey.
    #[serde(default = "yes")]
    pub floors: bool,
    /// Bushes and grass that hide, and trees, houses and ground drawn with more of what they are made of (green.rs).
    #[serde(default)]
    pub green: bool,
    /// With `like`: what the organiser published on 2026-12-28 about the screen and the keys. The camera starts behind the shoulder, the picture is
    /// 90 degrees across, the health bar stands where their own reader looks for it, the right button held shoulders and tapped takes the
    /// sights in either view, `7` heals, and the wheel wants the mouse to pick.
    #[serde(default)]
    pub official_screen: bool,
    /// People with limbs, houses with frames and plaster, trees with branches, and a sun that throws shadows (look.rs). Goes with `green`.
    /// Houses, trees and things stand where they do without it, but what hides and what a round meets is what is drawn: crowns and rocks have their
    /// true shape, who lies is as long as he looks, and leaves stop no feet. Points with and without it are not of the same matches.
    #[serde(default)]
    pub close: bool,
    /// With `close`: light and colours beyond those the eye was taught in, to see whether it knows a thing or only its paint.
    #[serde(default)]
    pub strange: bool,
    /// With `close` and `real`: every gun climbs and wanders its own way, the aim drifts, a breath can be held, and the rounds of the bots stray by the
    /// same law as those of the player (arms.rs).
    #[serde(default)]
    pub handling: bool,
    /// Holding the rifle up tires the arms; sprinting and leaping tire the legs. The original has neither, as far as is known: off to practise for it.
    #[serde(default)]
    pub arms_tire: bool,
    #[serde(default)]
    pub legs_tire: bool,
    /// With `real`: helmets and vests of three levels, each with what it has left (armour.rs); a face that only a visor guards; and doors that can be kicked
    /// in (kicks.rs), with `close`.
    #[serde(default)]
    pub armour_levels: bool,
    #[serde(default)]
    pub open_faces: bool,
    #[serde(default)]
    pub kicks_doors: bool,
    /// `q` and `e` lean to the left and to the right as long as they are held (lean.rs), and bots that know how lean out from behind things.
    #[serde(default)]
    pub leans: bool,
    /// Two long guns are carried, each with its own rounds, and changed with `1` and `2` (kit.rs).
    #[serde(default)]
    pub two_guns: bool,
    /// Sights, muzzles, grips, magazines and what goes on the rail lie about and change what a gun does (kit.rs).
    #[serde(default)]
    pub parts: bool,
    /// With `parts`: what goes on a gun is what goes on one of its class, muzzles, magazines and rounds are for one gun, and weight and distance count by
    /// it (fitting.rs). Our own rules, and not those of the official game.
    #[serde(default)]
    pub parts_fit: bool,
    /// Lamps can be put on: they light, give away and blind (lamp.rs). With `parts`, or there are none.
    #[serde(default)]
    pub lamps: bool,
    /// With `lamps`: a lamp that is on is fired at by whoever sees it, and whoever it blinds fires on, wide of him who holds it.
    #[serde(default)]
    pub lamps_draw_fire: bool,
    /// Guns, things, people, houses, ground and plants drawn with much more of what they are made of. Nothing stands elsewhere for it and nothing hides more
    /// or less: it is the picture alone.
    #[serde(default)]
    pub detailed: bool,
    /// For people who look on every head whose face shows lies under a mosaic (mosaic.rs). The player's eye gets the picture without it.
    #[serde(default)]
    pub faces_blurred: bool,
    /// With `detailed`: whoever is on a side wears its colour on both arms, and who sees it knows him by it (armband.rs).
    #[serde(default)]
    pub armbands: bool,
    /// Drones with cameras and rolls of wire lie about (drone.rs, tripwire.rs). With `parts`.
    #[serde(default)]
    pub drones: bool,
    /// Rooms without windows are dim by day while their doors are shut.
    #[serde(default)]
    pub dim_rooms: bool,
    /// 0 day to 1 night.
    #[serde(default)]
    pub dark: f32,
    /// What the match is about. A raid has a map, an end and a bag of its own (raid.rs); best made by [`BattleConfig::raid`].
    #[serde(default, skip_serializing_if = "super::raid::Mode::is_zone")]
    pub mode: super::raid::Mode,
    /// Which of the maps a raid goes through (maps.rs).
    #[serde(default)]
    pub map: super::maps::Map,
    /// A day without a sun behind a pale mist: the sky is bright, and what lies under it dark (look.rs).
    #[serde(default)]
    pub misty: bool,
    /// All of the game in every mode: a bag and what it weighs, seven parts of a body, hunger and thirst, kinds of rounds. Only how a match is won is the
    /// matter of `mode`. A raid always has it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    /// Nobody is at his full speed at once, and nobody stops at once (momentum.rs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inertia: bool,
    /// Steps sound after what one steps on, as it is to be seen: grass, leaves, gravel, sand, mud, water that stands, tar, tiles (sound.rs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub treads: bool,
    /// Tables, beds, shelves and what else people live with stand in the houses (furniture.rs). With `close`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub furnished: bool,
    /// Rounds go through what is thin or soft enough (through_walls.rs).
    #[serde(default)]
    pub pierces: bool,
    /// Who stands near a blast, also behind a wall, or in a room with a stun grenade, has not the full command of his body for a while (shaken.rs).
    #[serde(default)]
    pub shakes: bool,
    /// Barbed wire rattles, catches and cuts (barbed.rs).
    #[serde(default)]
    pub wire_cuts: bool,
    /// Magazines are things with rounds of their own, and loose rounds have to be pressed into them (magazines.rs).
    #[serde(default)]
    pub magazines: bool,
    /// Nothing over their heads says who is of one's own side: players know it by words, bands and their eyes (asks.rs).
    #[serde(default)]
    pub unmarked: bool,
    /// After a stun grenade eyes come back bit by bit (dazed.rs).
    #[serde(default)]
    pub eyes_come_back: bool,
    /// Dark glasses lie about (shades.rs). With `parts`.
    #[serde(default)]
    pub eyewear: bool,
    /// Earpieces and headsets lie about (earwear.rs). With `parts`.
    #[serde(default)]
    pub earwear: bool,
    /// Houses have lamps, and a round puts them out (house_lamps.rs). With `close`.
    #[serde(default)]
    pub lamps_break: bool,
    /// The picture has the shadows and the colours of a player who set them to his taste (grade.rs).
    #[serde(default)]
    pub graded: bool,
    /// Sights for the night lie about (night_sights.rs). With `parts`.
    #[serde(default)]
    pub night_sights: bool,
    /// Rooms are gone into by the edge of the door and corner by corner: by the player (rooms_in.rs, rooms_together.rs) and by the bots that know how
    /// (bots_rooms.rs).
    #[serde(default)]
    pub rooms: bool,
    /// On foot the picture comes from a camera worn on the chest, through its lens (bodycam.rs), and not from the eye. With `close`; behind the shoulder, in
    /// the air, at a wheel, in the water and through a scope all is as without it.
    #[serde(default)]
    pub body_camera: bool,
}

fn yes() -> bool {
    true
}

impl BattleConfig {
    pub fn drawn(&self) -> super::senses::Drawn {
        use super::senses::Drawn;
        match (self.close, self.graded) {
            (true, true) => Drawn::Graded,
            (true, false) => Drawn::Close,
            _ => Drawn::Flat,
        }
    }
}

impl Default for BattleConfig {
    fn default() -> Self {
        BattleConfig { size_m: 800.0, bots: 99, first_wait_s: 60.0, voices: 0, bots_play: Level::Old, throwables: false, real: false, like: false, streamed: false, floors: true, green: false, official_screen: false, close: false, strange: false, handling: false, arms_tire: false, legs_tire: false, two_guns: false, parts: false, parts_fit: false, lamps: false, dim_rooms: false, dark: 0.0, armour_levels: false, open_faces: false, kicks_doors: false, leans: false, mode: super::raid::Mode::Zone, map: super::maps::Map::Foundry, misty: false, whole: false, inertia: false, treads: false, furnished: false, pierces: false, shakes: false, wire_cuts: false, magazines: false, unmarked: false, eyes_come_back: false, eyewear: false, earwear: false, lamps_break: false, night_sights: false, graded: false, lamps_draw_fire: false, drones: false, rooms: false, detailed: false, faces_blurred: false, armbands: false, body_camera: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Solid {
    Wall,
    Roof,
    /// A slab of the pitched roof that stands on the flat one, with `close`. It is drawn as one slope (houses.rs).
    Slope,
    /// A floor above the ground, or a step of the stairs.
    Floor,
    /// Seen through, not walked through, and gone with the first round or whoever vaults through it.
    Glass,
    /// A leaf of a door: solid while it is shut (doors.rs).
    Door,
    Rock,
    Trunk,
    Leaves,
}

/// A box that stops walkers and shots.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub lo: [f32; 2],
    pub hi: [f32; 2],
    pub y: [f32; 2],
    pub solid: Solid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LootKind {
    Rifle,
    Ammo,
    Vest,
    Helmet,
    Medkit,
    Grenade,
    Smoke,
    Stun,
    /// Only where the rules are like the official ones.
    Scope,
}

impl LootKind {
    pub const ALL: [LootKind; 8] = [LootKind::Rifle, LootKind::Ammo, LootKind::Vest, LootKind::Helmet, LootKind::Medkit, LootKind::Grenade, LootKind::Smoke, LootKind::Stun];
}

#[derive(Clone, Copy, Debug)]
pub struct Loot {
    pub kind: LootKind,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub taken: bool,
    /// Which gun a rifle is, of [`real::GUNS`]. With `parts_fit` also for which rounds are, and for what a scope is made.
    pub gun: u8,
}

impl Loot {
    /// The key picks it up, and the screen says so.
    pub fn in_reach_of(&self, f: &Fighter) -> bool {
        !self.taken && (self.y - f.y).abs() < 1.6 && (self.x - f.x).hypot(self.z - f.z) < 1.8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeathCause {
    Shot,
    Zone,
    Fall,
    /// Of a raid: blood that ran, or nothing left to live on.
    Wasted,
}

#[derive(Clone, Debug)]
pub struct Fighter {
    pub x: f32,
    /// Height of the feet.
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Of one side nobody is the foe of another; 0: he is alone.
    pub side: u8,
    /// 0 standing, 1 crouched, 2 prone.
    pub stance: usize,
    pub health: f32,
    pub alive: bool,
    /// When it fell: its body lies there for a while, and its box for good.
    pub fell: Option<u64>,
    pub armed: bool,
    pub mag: u32,
    pub spare: u32,
    pub gun: u8,
    pub scope: bool,
    pub vest: bool,
    pub helmet: bool,
    /// What the vest and the helmet still stand, by the real rules.
    pub vest_left: f32,
    pub helmet_left: f32,
    pub worn: super::armour::Worn,
    pub boots: super::kicks::Boots,
    pub medkits: u32,
    pub grenades: u32,
    pub smokes: u32,
    pub stuns: u32,
    /// Steps for which it sees nothing after a stun grenade.
    pub blind: u32,
    in_hand: LootKind,
    /// Steps until the grenade in the hand leaves it; it lives already.
    pub(super) throw_left: u32,
    /// Of a bot: so long after it left the hand it bursts, as it has let it burn; 0: as the fuse is.
    pub(super) throw_flight: u32,
    pub kills: u32,
    pub place: u32,
    pub died_of: Option<DeathCause>,
    pub reload_left: u32,
    pub heal_left: u32,
    pub flash_left: u32,
    /// What a blast near by has left of his command over himself (shaken.rs).
    pub shaken: super::shaken::Shaken,
    /// Barbed wire he went into (barbed.rs).
    pub barbs: super::barbed::Barbs,
    /// What he can put into his guns (magazines.rs).
    pub mags: super::magazines::Magazines,
    /// With his own side (standing.rs).
    pub standing: super::standing::Standing,
    cooldown: u32,
    recoil: f32,
    /// Strength, breath and what the rifle does to its aim, with the closer look.
    pub arms: super::arms::Arms,
    /// When it last fired: for a while its flash and its rounds say where it is, whatever grows about it.
    pub(super) fired_at: Option<u64>,
    /// 0 to 1: how far a grenade is meant to go.
    pub throw_hard: f32,
    pub(super) stride: f32,
    /// All the metres it went, so that its legs keep step with the ground. Only the picture asks for it.
    pub gone: f32,
    /// 0 to 1: how far its rifle has come up to its shoulder. Only the picture asks for it.
    pub raised: f32,
    /// Drawn as long as somebody is, and met by a round as long: before, whoever lay was a square of a metre. With `close`.
    pub stretched: bool,
    /// Of somebody who lies: how the ground rises a metre to his right and before him, and how far behind him his legs have room.
    pub rise: [f32; 2],
    pub room: f32,
    /// Metres a second downwards, while nothing carries it.
    pub(super) falls: f32,
    /// Steps since nothing carries it, and how it comes to the ground just now. With `close`.
    pub(super) flies: u32,
    pub(super) lands: Option<Landing>,
    pub(super) vault: Option<Vault>,
    /// How far he leans to his right, of all he can; to his left if less than nothing.
    pub lean: f32,
    /// Where his feet stand and how far he is from one stance to the next. With `close`.
    pub legs: super::legs::Legs,
    /// The gun on his back, what is fixed to the one in his hands, and his lamp (kit.rs).
    pub kit: super::kit::Kit,
    /// How high the thing lies that it goes for.
    pub(super) goal_y: f32,
    pub moving: bool,
    pub momentum: super::momentum::Momentum,
    pub swims: bool,
    pub(super) goal: (f32, f32),
    target: Option<usize>,
    seen_for: u32,
    pub(super) turn_side: f32,
    pub(super) mind: Mind,
    /// Where it was in the last steps: an eye is never quite where the other is now.
    pub(super) trail: [(f32, f32); TRAIL],
}

impl Fighter {
    pub fn eye(&self) -> [f32; 3] {
        self.on_him(self.eye_high() - self.dips())
    }

    /// The camera, pushed in by a wall, stands so near behind him that his own back would fill the picture.
    pub fn is_not_drawn_from(&self, camera: [f32; 3]) -> bool {
        let eye = self.eye();
        camera != eye && (self.x - camera[0]).hypot(self.z - camera[2]) < 0.75 && (camera[1] - eye[1]).abs() < 0.8
    }

    /// The rifle is at its shoulder: it has somebody before it, or has just fired. Only the picture asks for it.
    pub(super) fn takes_aim(&self, step: u64) -> bool {
        let sees = self.target.is_some() || self.mind.known.is_some_and(|k| k.seen);
        self.armed && (sees || self.flash_left > 0 || self.fired_at.is_some_and(|at| step.saturating_sub(at) < GIVEN_AWAY))
    }

    /// Where it wants to go, for whoever looks for what went wrong.
    pub fn goal_text(&self) -> String {
        format!("{:.1},{:.1},{:.1}", self.goal.0, self.goal_y, self.goal.1)
    }

    /// The middle of the chest.
    pub fn chest(&self) -> [f32; 3] {
        self.on_him((self.tall() - self.dips()) * 0.66)
    }

    /// Set down somewhere else, it was there before.
    pub(super) fn stays_put(&mut self) {
        self.trail = [(self.x, self.z); TRAIL];
        self.momentum = Default::default();
    }

    /// How fast it went over the last steps, east and north.
    pub(super) fn trail_speed(&self, step: u64) -> [f32; 2] {
        const OVER: u64 = 6;
        let at = |ago: u64| self.trail[(step.saturating_sub(ago) % TRAIL as u64) as usize];
        let (now, then) = (at(1), at(1 + OVER));
        let v = [(now.0 - then.0) / (OVER as f32 * STEP_S), (now.1 - then.1) / (OVER as f32 * STEP_S)];
        // Set down somewhere else it did not go there.
        if v[0].hypot(v[1]) > 12.0 { [0.0; 2] } else { v }
    }

    /// Where one who sees everything `late` steps late takes it to be, carrying on by `lead` of the way it was going. Who
    /// changes sides is not there.
    pub(super) fn taken_to_be(&self, step: u64, late: u64, lead: f32) -> (f32, f32) {
        let at = |ago: u64| self.trail[(step.saturating_sub(ago) % TRAIL as u64) as usize];
        let (then, before) = (at(late), at(late + 3));
        let on = late as f32 * lead / 3.0;
        (then.0 + (then.0 - before.0) * on, then.1 + (then.1 - before.1) * on)
    }

    fn at(x: f32, z: f32, yaw: f32) -> Self {
        Fighter {
            x, y: 0.0, z, yaw, pitch: 0.0, side: 0, stance: 0, health: 100.0, alive: true, fell: None, armed: false, mag: 0, spare: 0, gun: 0, scope: false, vest: false, helmet: false, vest_left: 0.0, helmet_left: 0.0, worn: Default::default(), boots: Default::default(),
            medkits: 0, grenades: 0, smokes: 0, stuns: 0, blind: 0, in_hand: LootKind::Grenade, throw_left: 0, throw_flight: 0, kills: 0, place: 0, died_of: None, reload_left: 0, heal_left: 0, flash_left: 0, shaken: Default::default(), barbs: Default::default(), mags: Default::default(), standing: Default::default(), cooldown: 0, recoil: 0.0, arms: Default::default(), fired_at: None, throw_hard: 1.0,
            momentum: Default::default(), stride: 0.0, gone: 0.0, raised: 0.0, stretched: false, rise: [0.0; 2], room: -LIES_TO, falls: 0.0, flies: 0, lands: None, vault: None, lean: 0.0, legs: Default::default(), kit: Default::default(), goal_y: 0.0, moving: false, swims: false, goal: (x, z), target: None, seen_for: 0, turn_side: 1.0, mind: Mind::default(), trail: [(x, z); TRAIL],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Zone {
    pub x: f32,
    pub z: f32,
    pub r: f32,
}

impl Zone {
    pub fn outside(&self, x: f32, z: f32) -> f32 {
        ((x - self.x).hypot(z - self.z) - self.r).max(0.0)
    }
}

/// A grenade on its way.
#[derive(Clone, Copy, Debug)]
pub struct Flying {
    pub kind: LootKind,
    pub at: [f32; 3],
    pub(super) speed: [f32; 3],
    pub(super) left: u32,
    pub(super) by: usize,
    pub(super) touched: bool,
    /// Steps since it left the hand.
    pub(super) flown: u32,
}

/// A pane that broke: its number among the blocks, when, and which way it was struck, over the ground.
#[derive(Clone, Copy, Debug)]
pub struct Shards {
    pub pane: u32,
    pub step: u64,
    pub way: [f32; 2],
}

/// Something that struck the player or went by close to it. For scoring only.
#[derive(Clone, Debug, Serialize)]
pub struct UnderFire {
    pub step: u64,
    /// `hit`, `by` (a bullet that went past within two metres), `strikes` (one that struck something within two metres), `blast`.
    pub what: &'static str,
    pub who: usize,
    /// Degrees from where the player looks to who fired, to the right; and how far he is.
    pub off: f32,
    pub far: f32,
    /// Metres from the chest, of a bullet that did not hit.
    pub misses: f32,
    pub harm: f32,
    pub health: f32,
    pub stance: usize,
    /// How fast the player goes across the line of fire, m/s.
    pub across: f32,
}

/// Smoke that hides who stands in or behind it. Nobody publishes how long and how wide it is on the PC: both are assumed.
#[derive(Clone, Copy, Debug)]
pub struct Cloud {
    pub at: [f32; 3],
    pub age: u32,
}

const CLOUD_M: f32 = 5.0;
const CLOUD_STEPS: u32 = 30 * 28;

impl Cloud {
    pub fn radius(&self) -> f32 {
        CLOUD_M * (self.age as f32 / 45.0).min(1.0) * ((CLOUD_STEPS - self.age.min(CLOUD_STEPS)) as f32 / 90.0).min(1.0)
    }
}

/// A sound as the bots know it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Noise {
    pub kind: SoundKind,
    pub at: [f32; 3],
    pub step: u64,
    pub by: usize,
    /// How far it carries, of what such a sound does: a silencer.
    pub carries: f32,
}

/// What a scorer may read after or beside the match. The player never gets it.
#[derive(Clone, Debug, Serialize)]
pub struct BattleTruth {
    pub step: u64,
    pub alive: u32,
    pub place: u32,
    pub kills: u32,
    pub points: u32,
    pub survival_s: f32,
    pub died_of: Option<DeathCause>,
    pub health: f32,
    pub armed: bool,
    pub damage: f32,
    pub shots: u32,
    /// Fired at somebody who was dead for more than a second, with nobody alive beside him. The rest of the burst that felled him is none of these.
    pub shots_at_dead: u32,
    pub hits: u32,
    pub reloads_when_empty: u32,
    pub picked_up: u32,
    pub outside_zone_s: f32,
    pub walked_m: f32,
    pub stuck_s: f32,
    /// Alive with an empty rifle and rounds beside it.
    pub empty_s: f32,
    pub under_fire: Vec<UnderFire>,
    /// When it came down from the plane, how far from a house, and when it had its first rifle. Only of matches that begin in a plane.
    pub landed_s: Option<f32>,
    pub landed_from_house_m: Option<f32>,
    pub rifle_s: Option<f32>,
    /// By the player: window panes, by his rounds and by himself; how often he went over a sill or a wall, and how often he came down from a storey
    /// or more. With the closer look.
    pub panes_broken: u32,
    pub vaults: u32,
    pub drops: u32,
    pub doors_opened: u32,
    pub doors_kicked: u32,
    /// From the plane to the ground: how long, how long of that the map lay open, and how long it held the key for free look.
    pub flight_s: f32,
    pub flight_map_open_s: f32,
    pub free_look_s: f32,
    /// How long its head was out to a side, by half of what it can or more: the keys for it were taken for days and did nothing.
    #[serde(default)]
    pub leaned_s: f32,
    /// Seconds it stood still on its feet, knees or belly with a gun while somebody lived within 150 m, and of these: something that stops a round stood
    /// within 1.5 m of its chest, on the side of whoever fired at it in the last ten seconds, else of the nearest.
    #[serde(default)]
    pub still_s: f32,
    #[serde(default)]
    pub still_covered_s: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Tally {
    /// What he let fall from a drone, and how many drones he shot down.
    pub dropped: u32,
    pub drones_shot: u32,
    /// How often somebody knew where he is by the drone over him, and how often his own was shot down.
    pub given_away: u32,
    pub drones_lost: u32,
    pub damage: f32,
    shots: u32,
    at_dead: u32,
    pub hits: u32,
    pub(super) reloads: u32,
    picked: u32,
    outside: u32,
    pub walked: f32,
    stuck: u32,
    leaned: u32,
    empty: u32,
    survived: u64,
    pub landed: Option<u64>,
    pub lands_from_house: f32,
    rifle: Option<u64>,
    panes: u32,
    vaults: u32,
    pub doors: u32,
    pub kicks: u32,
    pub drops: u32,
    pub flight: u32,
    pub flight_map: u32,
    pub free_look: u32,
    still: u32,
    covered: u32,
    /// For a drill: when the player fired first, and how many of his rounds something solid took within three metres.
    pub first_shot: Option<u64>,
    /// Rounds of his that went through something (through_walls.rs).
    pub pierced: u32,
    pub into_cover: u32,
}

#[derive(Clone)]
pub struct Battle {
    pub seed: u64,
    pub config: BattleConfig,
    pub step: u64,
    /// Land, blocks and grid never change: copies of a game share them.
    pub land: Arc<Land>,
    pub blocks: Arc<Vec<Block>>,
    pub houses: Arc<Vec<House>>,
    /// How the houses look, with `close`.
    pub homes: Option<Arc<super::houses::Homes>>,
    /// Panes that are broken, by their number among the blocks.
    pub broken: std::collections::HashSet<u32>,
    /// The same in the order they broke, with the way that what broke them went: their shards lie there. With `close`.
    pub shards: Vec<Shards>,
    /// How every door stands, and the numbers of those that move. With `close`.
    pub doors: Vec<super::doors::Swing>,
    pub(super) swinging: Vec<u32>,
    pub loot: Vec<Loot>,
    /// Which helmet or vest a thing is, by its kind and place; and the pieces of those that broke.
    pub(super) kits: std::collections::HashMap<(LootKind, u32, u32), super::armour::Kit>,
    pub bits: Vec<super::armour::Bits>,
    /// For what the parts that lie there are made, by their number (fitting.rs).
    pub(super) makes: std::collections::HashMap<usize, u8>,
    /// Parts and dropped guns, beside the things of before (kit.rs).
    pub lying: Vec<super::kit::Lying>,
    pub house_lamps: super::house_lamps::HouseLamps,
    /// Number 0 is the player.
    pub fighters: Vec<Fighter>,
    /// Whose eyes, ears and hands the picture, the sound and the keys are: number 0, unless several play (seats.rs).
    pub me: usize,
    /// The seats of the others, while they do not sit there. Empty with one player.
    pub(super) parked: Vec<Option<super::seats::Seat>>,
    pub zone: Zone,
    pub next_zone: Zone,
    pub mixer: Mixer,
    /// Steps since a shot of the player last hit someone, and since the player was last hit.
    pub hit_mark: u32,
    pub hurt_mark: u32,
    pub green: Option<Arc<super::green::Green>>,
    pub(super) under_fire: Vec<UnderFire>,
    pub aiming: bool,
    /// The whole island lies open over the picture.
    pub map_open: bool,
    /// The wheel has drawn the open map nearer: a square of it, [`Battle::tile`].
    pub map_near: bool,
    /// Diagnosis only: whoever crouches or lies down is there at once, as by the other rules, to see what the time it takes is worth.
    pub ducks_at_once: bool,
    /// For a drill with one other: steps in which something of the player lay open to the other's eye, and how much of him, added up.
    pub(super) lies_open: Option<(u32, f32)>,
    /// Diagnosis only: nobody looks at the scenery, so that only the signs and the map are drawn.
    pub signs_only: bool,
    /// This picture is for people who look on (mosaic.rs), and not for the player's eye.
    pub(super) watched: bool,
    /// How far the head is turned from the body while LeftAlt is held.
    pub looks_aside: f32,
    /// And how far up: only on the way down from the plane, with `close`.
    pub tilts_aside: f32,
    pub(super) descent: super::like::Descent,
    /// The picture is taken from behind the right shoulder, not from the eye. `v` changes it; aiming and driving are seen by the eye.
    pub third: bool,
    /// The rifle at the shoulder with the view still behind it: the right button held in the third person. A tap of it takes the sights.
    pub shouldered: bool,
    pub(super) sights: bool,
    /// How the camera on his chest swings just now (bodycam.rs).
    pub(super) worn: super::bodycam::Worn,
    pub(super) right_for: u32,
    /// The mouse moved while the wheel was open.
    pub(super) picked: bool,
    pub flying: Vec<Flying>,
    pub clouds: Vec<Cloud>,
    pub bullets: Vec<real::Bullet>,
    pub drones: Vec<super::drone::Drone>,
    /// What the drones that follow somebody have felt about them.
    pub(super) felt: Vec<super::drone_follow::Felt>,
    /// Where drones came down.
    pub wrecks: Vec<[f32; 3]>,
    /// Wires that are stretched.
    pub trips: Vec<super::tripwire::Trip>,
    /// Barbed wire on the land (barbed.rs).
    pub(super) wires: Arc<Vec<super::barbed::Stretch>>,
    /// Sounds of the last moments, for the bots: each hears by its own distance.
    pub(super) noises: Vec<Noise>,
    /// The land and the roofs from above, drawn once: they do not change.
    pub(super) from_above: Arc<std::sync::OnceLock<Vec<[f32; 3]>>>,
    /// Shadows on the ground and the sky, kept when they were first looked at. With `close` only.
    pub(super) outdoors: Arc<super::outdoors::Outdoors>,
    grid: Arc<Vec<Vec<u32>>>,
    cells: usize,
    phase: u32,
    pub(super) phase_left: u32,
    pub(super) shrinking: bool,
    from_zone: Zone,
    pub(super) rng: Rng,
    pub(super) held: Vec<String>,
    pub(super) tally: Tally,
    over: bool,
    /// In a drill nobody has to be left for it to go on, and sounds may be given beforehand.
    pub(super) goes_on: bool,
    pub(super) script: Vec<(u64, SoundKind, [f32; 3])>,
    /// And others come at their step: which of the fighters, and as whom.
    pub(super) arrives: Vec<(u64, usize, Fighter)>,
    /// The player has not come down yet.
    pub(super) air: Option<Air>,
    pub cars: Vec<Car>,
    /// Which of them the player drives.
    pub drives: Option<usize>,
    /// Steps the healing wheel has been held.
    pub(super) wheel: u32,
    /// What the player holds instead of the rifle to throw it, and whether its pin is out.
    pub(super) to_throw: Option<LootKind>,
    pub(super) pin_out: bool,
    /// Steps the fuse of what the player holds has burnt already: with the pin out `r` lets it, as in the published controls.
    pub(super) burnt: Option<u32>,
    pub(super) shot_held: bool,
    /// Steps since the player began to aim: a scope shows nothing at first.
    pub(super) aims_for: u32,
    /// Everything that only a raid has.
    pub raid: Option<Box<super::raid::Raid>>,
}

/// Distance at which a ray from `o` along `d` enters a box, if it does.
pub fn ray_box(o: [f32; 3], d: [f32; 3], b: &Block) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, f32::INFINITY);
    for (o, d, lo, hi) in [(o[0], d[0], b.lo[0], b.hi[0]), (o[1], d[1], b.y[0], b.y[1]), (o[2], d[2], b.lo[1], b.hi[1])] {
        if d.abs() < 1e-9 {
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let (a, c) = ((lo - o) / d, (hi - o) / d);
        near = near.max(a.min(c));
        far = far.min(a.max(c));
    }
    (near <= far).then_some(near)
}

pub fn heading(yaw: f32, pitch: f32) -> [f32; 3] {
    [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()]
}

pub fn turn_between(from: f32, to: f32) -> f32 {
    let t = std::f32::consts::TAU;
    (to - from + t / 2.0).rem_euclid(t) - t / 2.0
}

/// The squares under a line from near to far, each with how far it goes: until `each` says enough.
#[allow(clippy::too_many_arguments)]
pub fn walk_cells(grid: &[Vec<u32>], cells: usize, x: f32, z: f32, dx: f32, dz: f32, reach: f32, mut each: impl FnMut(&[u32], f32) -> bool) {
    let flat = dx.hypot(dz);
    let cell_of = |x: f32, z: f32| { let (cx, cz) = ((x / CELL).floor(), (z / CELL).floor()); (cx >= 0.0 && cz >= 0.0 && cx < cells as f32 && cz < cells as f32).then(|| cz as usize * cells + cx as usize) };
    if flat < 1e-6 {
        if let Some(c) = cell_of(x, z) {
            each(&grid[c], reach);
        }
        return;
    }
    let (dx, dz) = (dx / flat, dz / flat);
    let (mut cx, mut cz) = ((x / CELL).floor() as i32, (z / CELL).floor() as i32);
    let (sx, sz) = (if dx >= 0.0 { 1 } else { -1 }, if dz >= 0.0 { 1 } else { -1 });
    let edge = |c: i32, s: i32| (c + i32::from(s > 0)) as f32 * CELL;
    let gap = |d: f32| if d.abs() < 1e-9 { f32::INFINITY } else { CELL / d.abs() };
    let first = |at: f32, c: i32, s: i32, d: f32| if d.abs() < 1e-9 { f32::INFINITY } else { (edge(c, s) - at) / d };
    let (mut tx, mut tz) = (first(x, cx, sx, dx), first(z, cz, sz, dz));
    let (gx, gz) = (gap(dx), gap(dz));
    let n = cells as i32;
    loop {
        if cx < 0 || cz < 0 || cx >= n || cz >= n {
            return;
        }
        let leaves = tx.min(tz);
        if each(&grid[(cz * n + cx) as usize], leaves) || leaves > reach {
            return;
        }
        if tx < tz {
            cx += sx;
            tx += gx;
        } else {
            cz += sz;
            tz += gz;
        }
    }
}

/// Somebody who watches a match step by step, with the sound of that step: to film it. It changes nothing.
pub type Film = Box<dyn FnMut(&Battle, &[i16]) + Send>;
static FILM: std::sync::Mutex<Option<Film>> = std::sync::Mutex::new(None);
static FILMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Every match of this program is filmed from here on. Only `examples/battle_film.rs` does.
pub fn films(film: Film) {
    *FILM.lock().expect("nobody films twice") = Some(film);
    FILMED.store(true, std::sync::atomic::Ordering::Relaxed);
}

impl Battle {
    pub fn new(seed: u64, config: BattleConfig) -> Self {
        if config.detailed {
            super::figure::rifles::made_ready();
        }
        let size = config.size_m.clamp(80.0, 4100.0);
        let config = BattleConfig { size_m: size, bots: config.bots.min(99), first_wait_s: config.first_wait_s.clamp(5.0, 600.0), voices: config.voices, ..config };
        let mut rng = Rng::new(seed ^ 0x6261_7474_6c65);
        let cells = (size / CELL).ceil() as usize;
        let mut plan = (config.mode == super::raid::Mode::Raid).then(|| (config.map.about().build)(seed));
        let land = if let Some(p) = &mut plan {
            let land = if p.meadows.is_empty() { Land::paved(size) } else { Land::laid(size, seed, &p.meadows, &p.trees) };
            p.blocks.extend(p.trees.iter().flat_map(|t| t.blocks(land.height(t.at[0], t.at[1]))));
            for t in &p.things {
                for (b, paint) in t.hull(&land) {
                    p.paint.insert(p.blocks.len() as u32, paint);
                    p.matter.insert(p.blocks.len() as u32, t.what.matter());
                    p.blocks.push(b);
                }
            }
            land
        } else { Land::new(seed, size, &mut rng) };
        let (mut blocks, mut loot, mut houses) = match &mut plan {
            Some(p) => (std::mem::take(&mut p.blocks), Vec::new(), p.houses.clone()),
            None => lay_out(&land, &mut rng, config.floors, config.whole),
        };
        if config.throwables {
            // With dice of their own: the island itself and what lay on it stay as they were.
            let mut dice = Rng::new(seed ^ 0x7468_726f_77);
            for b in blocks.iter().filter(|b| b.solid == Solid::Roof) {
                for (kind, chance) in [(LootKind::Smoke, 0.45), (LootKind::Stun, 0.2), (LootKind::Grenade, 0.25)] {
                    if dice.next_f32() < chance {
                        let (x, z) = (dice.range_f32(b.lo[0] + 1.2, b.hi[0] - 1.2), dice.range_f32(b.lo[1] + 1.2, b.hi[1] - 1.2));
                        loot.push(Loot { kind, x, y: land.surface(x, z), z, taken: false, gun: 0 });
                    }
                }
            }
        }
        if config.like {
            let mut dice = Rng::new(seed ^ 0x6775_6e73);
            for l in loot.iter_mut().filter(|l| l.kind == LootKind::Rifle) {
                l.gun = [0, 0, 0, 1, 1, 2, 2, 3][dice.below(8) as usize];
            }
            for b in blocks.iter().filter(|b| b.solid == Solid::Roof) {
                if dice.next_f32() < 0.2 {
                    let (x, z) = (dice.range_f32(b.lo[0] + 1.2, b.hi[0] - 1.2), dice.range_f32(b.lo[1] + 1.2, b.hi[1] - 1.2));
                    loot.push(Loot { kind: LootKind::Scope, x, y: land.surface(x, z), z, taken: false, gun: 0 });
                }
            }
        }
        // After the things: nothing that was laid out by the roofs changes.
        let lying = if config.parts { super::kit::strew(seed, &land, &blocks) } else { Vec::new() };
        let makes = if config.parts_fit { super::fitting::marks(seed, &mut loot, &lying) } else { Default::default() };
        let homes = config.close.then(|| Arc::new(super::houses::Homes::build(seed, &mut houses, &mut blocks, cells)));
        if config.close && !land.is_planted() {
            super::green::fuller(&land, &mut blocks);
        }
        // Last of all that has a number.
        let (stands, painted) = if config.whole && plan.is_none() && config.close { super::home_chests::furnishes(seed, &houses, &mut blocks) } else { Default::default() };
        // The chests of the houses are boards and thin sheet, not the concrete their colours would be taken for.
        let homes = homes.map(|mut h| { if let Some(h) = Arc::get_mut(&mut h) { h.matter.extend(painted.iter().map(|p| (*p.0, super::through_walls::BOARDS))); h.paint.extend(painted); } h });
        let homes = homes.map(|mut h| {
            if let Some(h) = Arc::get_mut(&mut h).filter(|_| config.furnished) {
                // What lies on a floor keeps its place, and so does where one stands to open a chest.
                let opens = stands.iter().flat_map(|(s, _)| [[0.0, 0.0], [0.2, 0.0], [-0.2, 0.0], [0.0, 0.2], [0.0, -0.2]].map(|[x, z]| [s.before[0] + x, s.before[1], s.before[2] + z]));
                let lies: Vec<[f32; 3]> = loot.iter().map(|l| [l.x, l.y, l.z]).chain(lying.iter().map(|l| l.at)).chain(opens).collect();
                (h.pieces, h.shades, h.props) = match &plan {
                    Some(plan) => {
                        let (mut pieces, mut shades) = super::furniture::dresses(seed, &houses, &mut blocks, &plan.paint, super::foundry::TABLE);
                        let mut props = Vec::new();
                        if plan.furnished {
                            // Before what can be searched somebody has to stand, and nothing is put onto what lies there.
                            let lies: Vec<[f32; 3]> = lies.iter().copied().chain(plan.floors.iter().map(|f| f.0)).chain(plan.clear.iter().copied()).chain(plan.chests.iter().flat_map(|c| (1..=3).map(|k| std::array::from_fn(|i| c.at[i] + (c.before[i] - c.at[i]) * k as f32 / 3.0)))).collect();
                            let (more, dark, drawn) = super::furniture::furnishes(seed, &houses, &mut blocks, &lies, config.detailed, &|house, storey| Some(plan.use_of(house, storey)));
                            pieces.extend(more);
                            dark.into_iter().for_each(|(at, all)| shades.entry(at).or_default().extend(all));
                            props = drawn;
                        }
                        if config.detailed {
                            props.extend(plan.things.iter().filter_map(|t| t.drawn(&land)));
                        }
                        (pieces, shades, props)
                    }
                    None => super::furniture::furnishes(seed, &houses, &mut blocks, &lies, config.detailed, &|_, _| None),
                };
                if config.detailed && plan.as_ref().is_none_or(|p| p.furnished) {
                    h.props.extend(houses.iter().enumerate().flat_map(|(n, home)| super::railings::of_a_house(home, n as u32)));
                }
            }
            h
        });
        let mut grid = vec![Vec::new(); cells * cells];
        for (i, b) in blocks.iter().enumerate() {
            let cell = |v: f32| ((v / CELL).max(0.0) as usize).min(cells - 1);
            let mut b = if config.close { super::green::as_far_as_it_hangs(b) } else { *b };
            if b.solid == Solid::Door {
                // Wherever it may swing to.
                (0..2).for_each(|k| (b.lo[k], b.hi[k]) = (b.lo[k] - super::doors::SWEEPS, b.hi[k] + super::doors::SWEEPS));
            }
            for cz in cell(b.lo[1])..=cell(b.hi[1]) {
                for cx in cell(b.lo[0])..=cell(b.hi[0]) {
                    grid[cz * cells + cx].push(i as u32);
                }
            }
        }
        let green = (config.green || config.close).then(|| Arc::new(super::green::Green::grow(seed, &land, &blocks, &grid, cells).closer(config.close)));
        let doors = homes.as_ref().map_or(Vec::new(), |h| vec![super::doors::Swing::default(); h.doors.len()]);
        let whole = Zone { x: size / 2.0, z: size / 2.0, r: size * if config.like { 0.7 } else { 0.75 } };
        let mut battle = Battle {
            seed, config, step: 0, land: Arc::new(land), blocks: Arc::new(blocks), houses: Arc::new(houses), homes, green, broken: Default::default(), shards: Vec::new(), doors, swinging: Vec::new(), loot, lying, makes, house_lamps: Default::default(), kits: Default::default(), bits: Vec::new(), fighters: Vec::new(), me: 0, parked: Vec::new(), zone: whole, next_zone: whole, mixer: Mixer::new(seed, config.voices), hit_mark: 999,
            hurt_mark: 999, under_fire: Vec::new(), aiming: false, map_open: false, map_near: false, ducks_at_once: false, lies_open: None, signs_only: false, watched: false, looks_aside: 0.0, tilts_aside: 0.0, descent: Default::default(), third: config.official_screen && !config.body_camera, worn: Default::default(), picked: false, shouldered: false, sights: false, right_for: 0, flying: Vec::new(), clouds: Vec::new(), bullets: Vec::new(), drones: Vec::new(), felt: Vec::new(), wrecks: Vec::new(), trips: Vec::new(), wires: Default::default(), noises: Vec::new(), from_above: Default::default(), outdoors: Default::default(), grid: Arc::new(grid), cells, phase: 0, phase_left: if config.like { real::ZONES[0].0 * STEPS_PER_S } else { (config.first_wait_s / STEP_S) as u32 }, shrinking: false, from_zone: whole,
            rng, held: Vec::new(), tally: Tally::default(), over: false, goes_on: false, script: Vec::new(), arrives: Vec::new(), air: None, cars: Vec::new(), drives: None, wheel: 0, to_throw: None, pin_out: false, burnt: None, shot_held: false, aims_for: 0, raid: None,
        };
        while battle.fighters.len() < config.bots as usize + 1 {
            let (x, z) = (battle.rng.range_f32(4.0, size - 4.0), battle.rng.range_f32(4.0, size - 4.0));
            let near_player = battle.fighters.first().is_some_and(|p| (p.x - x).hypot(p.z - z) < 25.0f32.min(size / 8.0));
            if battle.is_free(x, z) && battle.land.height(x, z) > 0.4 && !near_player {
                let yaw = battle.rng.range_f32(-3.1, 3.1);
                let mut f = Fighter::at(x, z, yaw);
                f.y = battle.land.height(x, z);
                f.mind.level = config.bots_play.of_bot(if config.bots_play == Level::Mixed { battle.rng.next_f32() } else { 0.0 });
                f.mind.habits = f.mind.level.habits();
                f.mind.peaceful = f.mind.level == Level::Calm && battle.rng.next_f32() < PEACEFUL;
                battle.fighters.push(Fighter { stretched: config.close, ..f });
            }
        }
        battle.fighters.iter_mut().for_each(|f| f.kit.fit = config.parts_fit);
        battle.deals_armour();
        battle.strews_wear();
        battle.strews_drones();
        battle.hangs_lamps(plan.as_ref().map_or(&[], |p| &p.lamps));
        battle.next_zone = battle.smaller_zone();
        if config.like {
            battle.cars = super::cars::park(&battle.land, seed, |x, z| battle.is_free(x, z));
            battle.board();
        }
        if let Some(plan) = plan {
            battle.begins_raid(plan);
        } else if battle.config.whole {
            battle.begins_whole(stands);
        }
        battle
    }

    /// Tests only: the player looks through the sights.
    #[cfg(test)]
    pub(super) fn sights_up(&mut self) {
        self.sights = true;
    }

    /// Nothing but flat ground: the shooting range.
    pub(super) fn clear_field(&mut self) {
        self.land = Arc::new(Land::flat(self.config.size_m));
        self.blocks = Arc::default();
        self.homes = None;
        self.doors.clear();
        self.swinging.clear();
        self.houses = Arc::default();
        self.outdoors = Arc::default();
        if let Some(r) = self.raid.as_mut().filter(|_| self.config.mode.is_zone()) {
            (r.locks, r.chests, r.crew.home) = (Vec::new(), Vec::new(), None);
        }
        Arc::make_mut(&mut self.grid).iter_mut().for_each(Vec::clear);
        // Whoever stood on a hill stands on the plain now.
        let ground = self.land.clone();
        self.fighters.iter_mut().for_each(|f| f.y = ground.height(f.x, f.z));
    }

    /// Flat ground with nothing on it but these blocks: a gym, for tests and pictures of how somebody moves.
    pub fn sets_up(&mut self, blocks: Vec<Block>) {
        self.clear_field();
        (self.air, self.green, self.broken) = (None, None, Default::default());
        self.loot.clear();
        self.cars.clear();
        let grid = Arc::make_mut(&mut self.grid);
        for (i, b) in blocks.iter().enumerate() {
            let cell = |v: f32| (v / CELL) as usize;
            for cz in cell(b.lo[1])..=cell(b.hi[1]) {
                (cell(b.lo[0])..=cell(b.hi[0])).for_each(|cx| grid[cz * self.cells + cx].push(i as u32));
            }
        }
        self.blocks = Arc::new(blocks);
    }

    pub(super) fn stand(&mut self, i: usize, at: (f32, f32), stance: usize) {
        let y = self.land.height(at.0, at.1);
        let f = &mut self.fighters[i];
        (f.x, f.y, f.z, f.stance, f.swims, f.health) = (at.0, y, at.1, stance, false, 100.0);
    }

    pub(super) fn cools(&mut self, i: usize) {
        self.fighters[i].cooldown = self.fighters[i].cooldown.saturating_sub(1);
    }

    /// Teaching only: from here on chance falls otherwise, so that a copy does not foretell what the game itself will do.
    pub fn other_dice(&mut self, seed: u64) {
        self.rng = Rng::new(seed ^ 0x6469_6365);
    }

    /// Puts the player down on the ground somewhere, looking some way: for pictures of every kind of place, not for matches.
    pub fn set_down(&mut self, x: f32, z: f32, yaw: f32) {
        self.air = None;
        let y = self.land.surface(x, z);
        let f = &mut self.fighters[self.me];
        (f.x, f.y, f.z, f.yaw, f.pitch, f.health) = (x, y, z, yaw, 0.0, 100.0);
    }

    /// Tests only: a block that was moved is looked for there as well.
    #[cfg(test)]
    pub(super) fn goes_in_the_grid(&mut self, block: u32, at: [f32; 2]) {
        let cell = self.cell_of(at[0], at[1]).expect("on the island");
        Arc::make_mut(&mut self.grid)[cell].push(block);
    }

    /// A flat empty island.
    #[cfg(test)]
    pub(super) fn lays_bare(&mut self) {
        self.land = Arc::new(Land::flat(self.config.size_m));
        self.outdoors = Arc::default();
        Arc::make_mut(&mut self.blocks).clear();
        self.homes = None;
        self.doors.clear();
        self.swinging.clear();
        Arc::make_mut(&mut self.grid).iter_mut().for_each(Vec::clear);
        let (x, z) = (self.fighters[self.me].x, self.fighters[self.me].z);
        (self.fighters[self.me].y, self.fighters[self.me].swims) = (self.land.surface(x, z), false);
    }

    /// Points to a unit of tangent in the picture when not aiming.
    pub fn focal(&self) -> f32 {
        if self.config.official_screen { super::view::OFFICIAL_FOCAL } else { super::view::focal() }
    }

    /// Where the picture looks: with the key for free look held not where the body does.
    pub fn looks(&self) -> f32 {
        self.fighters[self.me].yaw + self.looks_aside
    }

    /// How far up the picture looks.
    pub fn looks_up(&self) -> f32 {
        self.fighters[self.me].pitch + self.tilts_aside
    }

    pub fn cells_across(&self) -> usize {
        self.cells
    }

    /// The blocks that reach into one of these squares.
    pub(super) fn grid_at(&self, cx: usize, cz: usize) -> &[u32] {
        &self.grid[cz * self.cells + cx]
    }

    pub fn player(&self) -> &Fighter {
        &self.fighters[self.me]
    }

    /// Everybody but whoever sits before the screen.
    pub fn others(&self) -> impl Iterator<Item = &Fighter> {
        let me = self.me;
        self.fighters.iter().enumerate().filter(move |(i, _)| *i != me).map(|(_, f)| f)
    }

    pub fn alive(&self) -> u32 {
        self.fighters.iter().filter(|f| f.alive).count() as u32
    }

    pub fn over(&self) -> bool {
        self.over
    }

    /// A drill has seen what it came for.
    pub(super) fn ends_here(&mut self) {
        self.over = true;
    }

    /// Seconds until the zone starts or stops shrinking. The screen shows it.
    pub fn zone_clock_s(&self) -> (bool, f32) {
        (self.shrinking, self.phase_left as f32 * STEP_S)
    }

    /// Plays one act and shows what the player sees at its end and heard meanwhile.
    pub fn act(&mut self, chunk: &[StepInput]) -> Result<Shown, String> {
        let (step, audio, over) = self.act_unseen(chunk)?;
        Ok(Shown { step, frame: self.frame(), audio, over })
    }

    /// The same without drawing: the step it ends on, the sound, and whether the match is over.
    pub fn act_unseen(&mut self, chunk: &[StepInput]) -> Result<(u64, Vec<i16>, bool), String> {
        check_act_by(chunk, self.config.drones || self.config.unmarked)?;
        let mut audio = Vec::new();
        'act: for entry in chunk {
            for _ in 0..entry.repeat.0 {
                if self.over {
                    break 'act;
                }
                self.advance(entry);
                let before = audio.len();
                self.mix(&mut audio);
                if FILMED.load(std::sync::atomic::Ordering::Relaxed) {
                    if let Some(film) = FILM.lock().expect("one match at a time is filmed").as_mut() {
                        film(self, &audio[before..]);
                    }
                }
            }
        }
        Ok((self.step, audio, self.over))
    }

    /// The picture as it is drawn, before a stream takes its part.
    pub fn clear_frame(&self) -> crate::render::GameFrame {
        View::of(self).draw()
    }

    pub fn frame(&self) -> crate::render::GameFrame {
        let frame = View::of(self).draw();
        if self.config.streamed && !self.signs_only { super::video::streamed(&frame, 10.0) } else { frame }
    }

    pub(super) fn mix(&mut self, audio: &mut Vec<i16>) {
        let me = &self.fighters[self.me];
        let ear = me.eye();
        // Taken out for the call: the mixer asks the island what stands between a sound and the ear.
        let mut mixer = std::mem::take(&mut self.mixer);
        mixer.own = self.me;
        let mine = self.room_of(ear);
        mixer.step_through(self.step, ear, me.yaw + self.looks_aside, &|at, half| self.way_of_sound(at, half, ear, mine), audio);
        self.mixer = mixer;
    }

    pub fn truth(&self) -> BattleTruth {
        let (me, t) = (&self.fighters[self.me], &self.tally);
        // Of one side all who live are as far as the side is.
        let place = if me.alive { 1 + self.fighters.iter().enumerate().filter(|(i, f)| f.alive && !self.is_a_player(*i)).count() as u32 } else { me.place };
        BattleTruth {
            step: self.step, alive: self.alive(), place, kills: me.kills, points: placement_points(place) + me.kills,
            survival_s: t.survived as f32 * STEP_S, died_of: me.died_of, health: me.health, armed: me.armed, damage: t.damage, shots: t.shots, shots_at_dead: t.at_dead,
            hits: t.hits, reloads_when_empty: t.reloads, picked_up: t.picked, outside_zone_s: t.outside as f32 * STEP_S, walked_m: t.walked,
            under_fire: self.under_fire.clone(),
            stuck_s: t.stuck as f32 * STEP_S, leaned_s: t.leaned as f32 * STEP_S, empty_s: t.empty as f32 * STEP_S, landed_s: t.landed.map(|s| s as f32 * STEP_S), landed_from_house_m: t.landed.map(|_| t.lands_from_house),
            rifle_s: t.rifle.filter(|_| self.config.like).map(|s| s as f32 * STEP_S),
            panes_broken: t.panes, vaults: t.vaults, drops: t.drops, doors_opened: t.doors, doors_kicked: t.kicks,
            flight_s: t.flight as f32 * STEP_S, flight_map_open_s: t.flight_map as f32 * STEP_S, free_look_s: t.free_look as f32 * STEP_S,
            still_s: t.still as f32 * STEP_S, still_covered_s: t.covered as f32 * STEP_S,
        }
    }

    fn cell_of(&self, x: f32, z: f32) -> Option<usize> {
        let (cx, cz) = ((x / CELL).floor(), (z / CELL).floor());
        let n = self.cells as f32;
        (cx >= 0.0 && cz >= 0.0 && cx < n && cz < n).then(|| cz as usize * self.cells + cx as usize)
    }

    /// Calls `each` with the blocks of every cell the ray passes, nearest cells first, until it returns true.
    pub fn along(&self, x: f32, z: f32, dx: f32, dz: f32, reach: f32, each: impl FnMut(&[u32], f32) -> bool) {
        walk_cells(&self.grid, self.cells, x, z, dx, dz, reach, each);
    }

    /// Distance to the first wall, rock or tree, or to the ground, at most `reach`.
    pub fn first_block(&self, o: [f32; 3], d: [f32; 3], reach: f32) -> f32 {
        self.land.first_ground(o, d, self.first_solid(o, d, reach))
    }

    /// The same without the ground.
    pub fn first_solid(&self, o: [f32; 3], d: [f32; 3], reach: f32) -> f32 {
        self.first_but(o, d, reach, false, false)
    }

    /// The same for somebody who walks: with the closer look leaves stop no feet.
    pub fn first_for_feet(&self, o: [f32; 3], d: [f32; 3], reach: f32) -> f32 {
        self.first_but(o, d, reach, self.config.close, false)
    }

    /// The same for a round, ground and all: thin furniture stops none.
    pub fn first_for_rounds(&self, o: [f32; 3], d: [f32; 3], reach: f32) -> f32 {
        self.land.first_ground(o, d, self.first_but(o, d, reach, false, true))
    }

    fn first_but(&self, o: [f32; 3], d: [f32; 3], reach: f32, through_leaves: bool, through_thin: bool) -> f32 {
        let thin = |i: u32| through_thin && self.homes.as_ref().is_some_and(|h| h.pieces.get(&i).is_some_and(|p| p.thin));
        let flat = d[0].hypot(d[2]).max(1e-6);
        let mut best = reach;
        self.along(o[0], o[2], d[0], d[2], reach * flat, |ids, leaves| {
            for &i in ids {
                let b = &self.blocks[i as usize];
                if b.solid == Solid::Door {
                    best = best.min(self.meets_a_leaf(i, o, d, through_leaves).unwrap_or(best));
                    continue;
                }
                let Some(t) = ray_box(o, d, &if self.config.close { super::green::as_far_as_it_hangs(b) } else { *b }).filter(|t| *t < best && b.solid != Solid::Glass && !(through_leaves && b.solid == Solid::Leaves)) else { continue };
                // On the green island leaves stop a look and a round where they are drawn, on the bare one the whole box does.
                let t = match b.solid {
                    // So does a rock, with the closer look.
                    Solid::Rock if self.homes.is_some() => self.homes.as_ref().and_then(|h| h.meets_a_rock(i, o, d)),
                    Solid::Leaves if self.green.is_some() => super::green::meets_a_crown(&self.land, o, d, b, t, best, self.config.close, (i > 0).then(|| &self.blocks[i as usize - 1]).filter(|t| t.solid == Solid::Trunk)),
                    // Every trunk has its crown next to it in the list.
                    Solid::Trunk if self.config.close => self.blocks.get(i as usize + 1).filter(|c| c.solid == Solid::Leaves).map_or(Some(t), |c| super::green::meets_a_trunk(&self.land, o, d, b, c, t)),
                    Solid::Wall if thin(i) => None,
                    _ => Some(t),
                };
                best = best.min(t.unwrap_or(best));
            }
            best * flat <= leaves
        });
        best
    }

    pub fn blocked(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let far = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        far > 1e-3 && self.first_block(a, d.map(|v| v / far), far) < far - 1e-3
    }

    /// Puts something solid onto a field, for a drill.
    #[cfg(test)]
    pub(super) fn adds_block(&mut self, b: Block) {
        let mut all = self.blocks.to_vec();
        all.push(b);
        self.blocks = Arc::new(all);
        let n = self.blocks.len() as u32 - 1;
        let cell = |v: f32| ((v / CELL).max(0.0) as usize).min(self.cells - 1);
        let (xs, zs) = (cell(b.lo[0])..=cell(b.hi[0]), cell(b.lo[1])..=cell(b.hi[1]));
        let mut grid = (*self.grid).clone();
        for cz in zs {
            for cx in xs.clone() {
                grid[cz * self.cells + cx].push(n);
            }
        }
        self.grid = grid.into();
    }

    /// The house and the storey a place is in.
    pub fn room_of(&self, at: [f32; 3]) -> Option<super::rooms::Room> {
        self.houses.iter().enumerate().find_map(|(i, h)| h.storey_at(at).map(|s| (i, s)))
    }

    fn way_of_sound(&self, at: [f32; 3], half: f32, ear: [f32; 3], mine: Option<super::rooms::Room>) -> super::rooms::Way {
        let at = [at[0], at[1].max(self.land.surface(at[0], at[2]) + 0.3), at[2]];
        super::rooms::way(&self.houses, self.room_of(at), mine, at, ear, half, &|a, b| !self.muffled(a, b), &|pane| if self.blocks[pane as usize].solid == Solid::Door { self.doorway_is_shut(pane) } else { !self.broken.contains(&pane) })
    }

    /// Whether a house or a hill stands between a sound and an ear. A trunk or a crown does not dull it.
    fn muffled(&self, ear: [f32; 3], from: [f32; 3]) -> bool {
        let from = [from[0], from[1].max(self.land.surface(from[0], from[2]) + 0.6), from[2]];
        let d = [from[0] - ear[0], from[1] - ear[1], from[2] - ear[2]];
        let far = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if far < 0.5 {
            return false;
        }
        let d = d.map(|v| v / far);
        if self.land.first_ground(ear, d, far) < far - 0.7 {
            return true;
        }
        let mut found = false;
        self.along(ear[0], ear[2], d[0], d[2], far, |ids, _| {
            found |= ids.iter().filter(|i| !self.broken.contains(i) && (self.blocks[**i as usize].solid != Solid::Door || self.leaf_is_shut(**i))).map(|i| &self.blocks[*i as usize]).any(|b| matches!(b.solid, Solid::Wall | Solid::Roof | Solid::Floor | Solid::Glass | Solid::Door) && ray_box(ear, d, b).is_some_and(|t| t < far - 0.05));
            found
        });
        found
    }

    /// A sound for the player's ears and for the bots'.
    pub(super) fn sound(&mut self, kind: SoundKind, by: usize, at: [f32; 3]) {
        self.make_sound(kind, by, at, self.step);
        let carries = if kind == SoundKind::Shot { self.silenced(by) } else { self.floor_for(kind, at).carries() };
        self.noises.push(Noise { kind, at, step: self.step, by, carries });
    }

    /// A sound at a place, with what lies under the feet there and with the rifle of who made it. Whoever teaches the ears puts some in too.
    pub fn make_sound(&mut self, kind: SoundKind, by: usize, at: [f32; 3], step: u64) {
        let gun = self.fighters.get(by).map_or(0, |f| f.gun);
        let floor = self.floor_for(kind, at);
        if self.config.inertia && matches!(kind, SoundKind::Run | SoundKind::Walk) {
            if let Some(f) = self.fighters.get_mut(by) {
                f.momentum.slips = matches!(floor, super::sound::Floor::Puddle | super::sound::Floor::Mud);
            }
        }
        let carries = (kind == SoundKind::Shot).then(|| self.silenced(by));
        // It goes to the ears of every player.
        for mixer in std::iter::once(&mut self.mixer).chain(self.parked.iter_mut().flatten().map(|s| &mut s.mixer)) {
            mixer.make_with(kind, by, at, step, gun, floor);
            if let Some(part) = carries {
                mixer.last_carries(part);
            }
        }
    }

    /// What feet go on there; of other sounds nobody asks.
    pub(super) fn floor_for(&self, kind: SoundKind, at: [f32; 3]) -> super::sound::Floor {
        use super::sound::Floor;
        if !matches!(kind, SoundKind::Run | SoundKind::Walk) {
            return Floor::Soil;
        }
        if self.config.treads && self.config.detailed {
            let low = [at[0], at[1] + 0.1, at[2]];
            return self.floor_of_the_works(at).unwrap_or_else(|| match (self.room_of([at[0], at[1] + 0.3, at[2]]), &self.homes) {
                (Some((house, storey)), Some(homes)) => {
                    let over = low[1] - self.houses[house].floor - storey as f32 * super::rooms::STOREY;
                    // Not a step: he ran into something.
                    if over > 0.3 && self.touches_furniture([at[0], at[1], at[2]], 0.3).is_some_and(|p| p != super::furniture::Stuff::Cloth) {
                        return Floor::Wood;
                    }
                    homes.underfoot(house, storey, over > 0.3, [at[0], at[2]])
                }
                _ => self.outdoors.underfoot(self, at[0], at[2]),
            });
        }
        self.floor_of_the_works(at).unwrap_or(if self.room_of([at[0], at[1] + 0.3, at[2]]).is_some() { Floor::Wood } else { Floor::Soil })
    }

    /// Every whole pane along a way breaks.
    pub(super) fn breaks_panes(&mut self, o: [f32; 3], d: [f32; 3], reach: f32, by: usize) {
        self.strikes_lamps(o, d, reach, by);
        let mut hit = Vec::new();
        self.along(o[0], o[2], d[0], d[2], reach * d[0].hypot(d[2]).max(1e-6), |ids, _| {
            hit.extend(ids.iter().filter(|i| self.blocks[**i as usize].solid == Solid::Glass && !self.broken.contains(i) && ray_box(o, d, &self.blocks[**i as usize]).is_some_and(|t| t < reach)).copied());
            false
        });
        hit.sort_unstable();
        hit.dedup();
        for pane in hit {
            let b = self.blocks[pane as usize];
            self.broken.insert(pane);
            self.in_his_seat(by, |b| b.tally.panes += 1);
            if self.config.close {
                let flat = d[0].hypot(d[2]).max(1e-3);
                self.shards.push(Shards { pane, step: self.step, way: [d[0] / flat, d[2] / flat] });
            }
            self.sound(SoundKind::Glass, by, [(b.lo[0] + b.hi[0]) / 2.0, b.y[0] + 0.4, (b.lo[1] + b.hi[1]) / 2.0]);
        }
    }

    /// Over a sill, a low wall or a rock straight ahead, if there is room behind it. Glass in the way breaks. It takes most of a second,
    /// and behind a window of the upper floor there is only air.
    pub(super) fn vault(&mut self, i: usize) -> bool {
        let f = &self.fighters[i];
        if f.vault.is_some() || f.swims || f.falls > 0.0 || f.stance == 2 || f.lands.is_some() {
            return false;
        }
        let (x, feet, z, yaw) = (f.x, f.y, f.z, f.yaw);
        let at = |far: f32| (x + yaw.sin() * far, z + yaw.cos() * far);
        // What stands there between knee and chest, and nothing over it as high as somebody who ducks.
        let over = |far: f32| {
            let (px, pz) = at(far);
            let c = self.cell_of(px, pz)?;
            let here = self.grid[c].iter().filter(|b| self.blocks[**b as usize].solid != Solid::Door || self.leaf_is_shut(**b)).map(|b| &self.blocks[*b as usize]).filter(|b| b.solid != Solid::Glass && !(b.solid == Solid::Leaves && self.config.close) && px > b.lo[0] - 0.05 && px < b.hi[0] + 0.05 && pz > b.lo[1] - 0.05 && pz < b.hi[1] + 0.05);
            let (low, high): (Vec<&Block>, Vec<&Block>) = here.filter(|b| b.y[1] > feet + 0.35 && b.y[0] < feet + 2.6).partition(|b| b.y[1] < feet + 1.45);
            let top = low.iter().map(|b| b.y[1]).fold(f32::NEG_INFINITY, f32::max);
            Some((top, high.iter().all(|b| b.y[0] > top.max(feet) + 1.0)))
        };
        let Some(first) = (2..=10).map(|k| k as f32 * 0.1).find(|far| over(*far).is_some_and(|o| o.0.is_finite())) else { return false };
        let beyond = (1..=14).map(|k| first + k as f32 * 0.1).find(|far| over(*far).is_some_and(|o| !o.0.is_finite()));
        let clear = (0..=14).map(|k| first + k as f32 * 0.1).take_while(|far| beyond.is_some_and(|b| *far <= b)).all(|far| over(far).is_some_and(|o| o.1));
        let Some(to) = beyond.filter(|_| clear).map(|far| at(far + BODY_R + 0.12)) else { return false };
        // Nobody climbs over coils of blades.
        if self.config.wire_cuts && self.wire_between((x, z), to, feet) {
            return false;
        }
        let vault = if self.config.close {
            let Some((over, to)) = self.gets_over([x, feet, z], yaw, first) else { return false };
            Vault { to, left: over.over.how.steps(), over: Some(over) }
        } else {
            if !self.is_free_at(to.0, to.1, self.support(to.0, to.1, feet).max(feet - 1.2)) {
                return false;
            }
            self.breaks_panes([x, feet + 1.3, z], [yaw.sin(), 0.0, yaw.cos()], (to.0 - x).hypot(to.1 - z), i);
            Vault { to, left: VAULT_STEPS, over: None }
        };
        let f = &mut self.fighters[i];
        (f.vault, f.reload_left, f.heal_left, f.stance) = (Some(vault), 0, 0, 0);
        self.leapt(i);
        self.tally.vaults += u32::from(i == self.me);
        true
    }

    /// Carries on over what it vaults. Nothing else can be done meanwhile.
    pub(super) fn vaults_on(&mut self, i: usize) -> bool {
        let f = &mut self.fighters[i];
        let Some(vault) = f.vault else { return false };
        let (to, left) = (vault.to, vault.left);
        if let Some(over) = vault.over {
            self.climbs_on(i, vault, over);
        } else {
            let part = 1.0 / left as f32;
            (f.x, f.z) = (f.x + (to.0 - f.x) * part, f.z + (to.1 - f.z) * part);
            f.vault = (left > 1).then_some(Vault { left: left - 1, ..vault });
            f.moving = true;
        }
        if left == 1 {
            let f = &self.fighters[i];
            let (x, y, z) = (f.x, f.y, f.z);
            let ground = self.support(x, z, y);
            if f.flies > 0 {
                // Behind this window there is only air.
                return true;
            }
            if y - ground < FALLS_FROM {
                self.fighters[i].y = ground;
            }
            self.sound(SoundKind::Walk, i, [x, ground + 0.05, z]);
        }
        true
    }

    /// What carries somebody whose feet are at `feet`: the ground, a floor or a step he can get up on.
    pub(super) fn support(&self, x: f32, z: f32, feet: f32) -> f32 {
        let floors = |c: usize| self.grid[c].iter().map(|i| &self.blocks[*i as usize]).filter(|b| b.solid == Solid::Floor && b.y[1] <= feet + STEP_UP && x >= b.lo[0] && x <= b.hi[0] && z >= b.lo[1] && z <= b.hi[1]).map(|b| b.y[1]).fold(f32::NEG_INFINITY, f32::max);
        self.land.height(x, z).max(self.cell_of(x, z).map_or(f32::NEG_INFINITY, floors))
    }

    /// How high a thing lies that was dropped at this height: on the floor, the ground or the water.
    /// Whether a place is inside of something solid.
    pub(super) fn stands_in_something(&self, at: [f32; 3]) -> bool {
        self.cell_of(at[0], at[2]).is_some_and(|c| self.grid[c].iter().any(|i| { let b = &self.blocks[*i as usize]; !self.broken.contains(i) && (b.lo[0]..b.hi[0]).contains(&at[0]) && (b.lo[1]..b.hi[1]).contains(&at[2]) && (b.y[0]..b.y[1]).contains(&at[1]) }))
    }

    pub(super) fn lies_at(&self, x: f32, z: f32, from: f32) -> f32 {
        self.support(x, z, from).max(self.land.surface(x, z))
    }

    fn is_free(&self, x: f32, z: f32) -> bool {
        self.is_free_at(x, z, self.land.height(x, z))
    }

    pub(super) fn is_free_at(&self, x: f32, z: f32, feet: f32) -> bool {
        let s = self.config.size_m;
        if x < BODY_R || z < BODY_R || x > s - BODY_R || z > s - BODY_R {
            return false;
        }
        let touches = |i: &u32| {
            let b = &self.blocks[*i as usize];
            if b.solid == Solid::Glass && self.broken.contains(i) || b.solid == Solid::Door && !self.leaf_is_shut(*i) {
                return false;
            }
            // A crown as wide as it is drawn hangs over slopes beside its tree. Leaves stop nobody's feet; the trunk does.
            if b.solid == Solid::Leaves && self.config.close {
                return false;
            }
            let (nx, nz) = (x.clamp(b.lo[0], b.hi[0]), z.clamp(b.lo[1], b.hi[1]));
            (nx - x).hypot(nz - z) < BODY_R && b.y[0] < feet + 1.7 && b.y[1] > feet + if b.solid == Solid::Floor { STEP_UP } else { 0.3 }
        };
        [(-BODY_R, -BODY_R), (BODY_R, -BODY_R), (-BODY_R, BODY_R), (BODY_R, BODY_R)]
            .iter()
            .filter_map(|(ox, oz)| self.cell_of(x + ox, z + oz))
            .all(|c| !self.grid[c].iter().any(touches))
    }

    /// The numbers of the blocks near a place, some of them more than once.
    pub(super) fn ids_around(&self, x: f32, z: f32, reach: f32) -> impl Iterator<Item = u32> + '_ {
        let cell = |v: f32| ((v / CELL).floor().max(0.0) as usize).min(self.cells - 1);
        let (xs, zs) = (cell(x - reach)..=cell(x + reach), cell(z - reach)..=cell(z + reach));
        zs.flat_map(move |cz| xs.clone().map(move |cx| (cx, cz))).flat_map(|(cx, cz)| self.grid[cz * self.cells + cx].iter().copied())
    }

    /// Calls `each` with the blocks near a place.
    pub(super) fn around(&self, x: f32, z: f32, reach: f32, mut each: impl FnMut(&Block)) {
        let cell = |v: f32| ((v / CELL).floor().max(0.0) as usize).min(self.cells - 1);
        for cz in cell(z - reach)..=cell(z + reach) {
            for cx in cell(x - reach)..=cell(x + reach) {
                self.grid[cz * self.cells + cx].iter().for_each(|i| each(&self.blocks[*i as usize]));
            }
        }
    }

    /// Two bots alone, both armed, `far` metres apart and not facing each other: who is left? Neither in four minutes: nobody.
    pub fn duel(&mut self, a: Level, b: Level, far: f32) -> Option<usize> {
        self.duel_of((a, a.habits()), (b, b.habits()), far)
    }

    /// The same with habits of their own.
    pub fn duel_of(&mut self, a: (Level, Habits), b: (Level, Habits), far: f32) -> Option<usize> {
        for _ in 0..400 {
            let (x, z, way) = (self.rng.range_f32(40.0, self.config.size_m - 40.0), self.rng.range_f32(40.0, self.config.size_m - 40.0), self.rng.range_f32(-3.1, 3.1));
            let to = (x + way.sin() * far, z + way.cos() * far);
            if self.is_free(x, z) && self.is_free(to.0, to.1) && self.land.height(x, z) > 0.4 && self.land.height(to.0, to.1) > 0.4 {
                for (i, (px, pz), level) in [(1, (x, z), a), (2, to, b)] {
                    let yaw = self.rng.range_f32(-3.1, 3.1);
                    let mut f = Fighter::at(px, pz, yaw);
                    (f.y, f.armed, f.mag, f.spare, f.medkits, f.grenades) = (self.land.height(px, pz), true, MAG, 90, 1, 1);
                    (f.mind.level, f.mind.habits) = level;
                    self.fighters[i] = f;
                }
                break;
            }
        }
        self.loot.clear();
        self.fighters[self.me].alive = false;
        for _ in 0..7200 {
            self.advance(&StepInput::wait(1));
            // Without anything to want they look for each other.
            if self.step % 240 == 0 {
                let (one, two) = ((self.fighters[1].x, self.fighters[1].z), (self.fighters[2].x, self.fighters[2].z));
                (self.fighters[1].goal, self.fighters[2].goal) = (two, one);
            }
            match (self.fighters[1].alive, self.fighters[2].alive) {
                (true, false) => return Some(1),
                (false, true) => return Some(2),
                (false, false) => return None,
                _ => {}
            }
        }
        None
    }

    pub(super) fn lay(&mut self, kind: LootKind, at: (f32, f32)) {
        self.loot.push(Loot { kind, x: at.0, y: self.land.surface(at.0, at.1), z: at.1, taken: false, gun: 0 });
    }

    /// Whether someone could stand there, on whatever floor.
    pub fn room_for(&self, at: [f32; 3]) -> bool {
        self.is_free_at(at[0], at[2], at[1])
    }

    /// Whether someone could stand there.
    pub fn free(&self, x: f32, z: f32) -> bool {
        self.is_free(x, z)
    }

    fn smaller_zone(&mut self) -> Zone {
        let z = self.zone;
        let r = if self.config.like { z.r * real::ZONES[(self.phase as usize).min(8)].2 } else if self.phase == 0 { self.config.size_m * 0.3 } else if z.r < 4.0 { 0.0 } else { z.r * 0.55 };
        let s = self.config.size_m;
        for tries in 0..200 {
            let (a, d) = (self.rng.range_f32(0.0, std::f32::consts::TAU), self.rng.next_f32().sqrt() * (z.r - r).max(0.0));
            let (x, zz) = (z.x + a.cos() * d, z.z + a.sin() * d);
            if x > r.min(s / 2.0) && zz > r.min(s / 2.0) && x < s - r.min(s / 2.0) && zz < s - r.min(s / 2.0) && (tries > 150 || self.land.height(x, zz) > 0.8) {
                return Zone { x, z: zz, r };
            }
        }
        Zone { r, ..z }
    }

    pub(super) fn advance(&mut self, input: &StepInput) {
        self.advance_all(std::slice::from_ref(input));
    }

    /// One step, with what every player does in it.
    pub(super) fn advance_all(&mut self, inputs: &[StepInput]) {
        self.step += 1;
        self.they_lie();
        self.each_in_his_seat(|b, _| {
            b.hit_mark = b.hit_mark.saturating_add(1);
            b.hurt_mark = b.hurt_mark.saturating_add(1);
        });
        let due: Vec<_> = self.script.iter().filter(|s| s.0 == self.step).copied().collect();
        for (_, kind, at) in due {
            self.sound(kind, usize::MAX, at);
        }
        // Those a drill sends come at their step and not when the player has done with its act.
        while let Some(k) = self.arrives.iter().position(|a| a.0 <= self.step) {
            let (_, i, mut f) = self.arrives.remove(k);
            let at = (self.fighters[self.me].x, self.fighters[self.me].z);
            f.mind.known = f.mind.known.map(|k| super::bots::Known { at, step: self.step, ..k });
            self.fighters[i] = f;
        }
        self.move_zone();
        self.each_in_his_seat(|b, _| b.plane_goes_on());
        self.lamps_shine();
        self.swing_doors();
        (0..self.fighters.len()).for_each(|i| self.boots_go(i));
        self.each_in_his_seat(|b, k| b.does(&inputs[k]));
        let slot = (self.step % TRAIL as u64) as usize;
        self.fighters.iter_mut().for_each(|f| f.trail[slot] = (f.x, f.z));
        self.each_in_his_seat(|b, k| b.held = inputs[k].keys.clone());
        for i in 0..self.fighters.len() {
            if self.fighters[i].alive && !self.is_a_player(i) {
                self.think(i);
            }
        }
        for i in 0..self.fighters.len() {
            if i != self.me && self.is_a_player(i) { self.in_his_seat(i, |b| b.wear(i)) } else { self.wear(i) }
        }
        self.all_run_out();
        self.fly();
        self.drones_go_on();
        self.wires_go_on();
        if self.config.close {
            let at_once = self.ducks_at_once;
            let air: Vec<bool> = (0..self.players()).map(|i| self.is_in_the_air(i)).collect();
            for (i, f) in self.fighters.iter_mut().enumerate().filter(|(_, f)| f.alive && !f.is_kicking()) {
                f.legs_go(!f.swims && f.vault.is_none() && f.flies == 0 && !air.get(i).copied().unwrap_or(false), at_once);
            }
        }
        if let Some((steps, much)) = self.lies_open.filter(|_| self.fighters[1].alive) {
            let part = super::cover_drills::shows_of(self, 0, self.fighters[1].eye());
            self.lies_open = Some(if part > 0.03 { (steps + 1, much + part) } else { (steps, much) });
        }
        let now = self.step;
        self.noises.retain(|n| now - n.step < 45);
        self.each_in_his_seat(|b, _| b.counts_him());
        if self.config.body_camera {
            self.each_in_his_seat(|b, _| b.camera_swings());
        }
        let left = (0..self.players()).any(|i| self.fighters[i].alive);
        if self.raid.is_some() && self.raid_goes_on() || !left || !self.goes_on && !self.somebody_else_lives() {
            self.over = true;
            // Of one side all have won.
            (0..self.players()).filter(|i| self.fighters[*i].alive || self.players() > 1 && left).collect::<Vec<_>>().into_iter().for_each(|i| self.fighters[i].place = 1);
        }
    }

    /// Whether anybody but the players is left.
    fn somebody_else_lives(&self) -> bool {
        self.fighters.iter().enumerate().any(|(i, f)| f.alive && !self.is_a_player(i))
    }

    /// What a player does in a step.
    fn does(&mut self, input: &StepInput) {
        if !self.fighters[self.me].alive {
            return;
        }
        // In the air and at a wheel as well: a player who pressed it there took itself to look by the eye for the whole match, and it was the other way about.
        self.third ^= self.pressed(input, "v") && !self.config.body_camera;
        match (self.air, self.drives) {
            (Some(air), _) => self.fly_in(input, air),
            (None, Some(car)) => {
                self.fighters[self.me].lean = 0.0;
                self.drive(input, car)
            }
            _ => self.play(input),
        }
    }

    fn counts_him(&mut self) {
        if !self.fighters[self.me].alive {
            return;
        }
        self.tally.survived += 1;
        let me = &self.fighters[self.me];
        self.tally.outside += u32::from(self.zone.outside(me.x, me.z) > 0.0);
        if let Some(covered) = self.stands_still_covered() {
            self.tally.still += 1;
            self.tally.covered += u32::from(covered);
        }
        let me = &self.fighters[self.me];
        self.tally.empty += u32::from(me.armed && me.mag == 0 && me.spare > 0 && me.reload_left == 0);
    }

    /// Whether the player, who stands still with his gun, has something before him that stops a round on the side of the danger. None: he goes, has no
    /// gun, or nobody is near.
    fn stands_still_covered(&self) -> Option<bool> {
        let me = &self.fighters[self.me];
        if !me.armed || me.moving || me.swims || me.vault.is_some() || self.air.is_some() || self.drives.is_some() {
            return None;
        }
        let away = |f: &Fighter| (f.x - me.x).hypot(f.z - me.z);
        let shot_at = self.under_fire.iter().rev().take_while(|u| u.step + 300 > self.step).filter(|u| u.what != "blast").map(|u| &self.fighters[u.who]).find(|f| f.alive && f.x != me.x);
        let he = shot_at.or_else(|| self.fighters.iter().enumerate().filter(|(j, _)| *j != self.me && self.are_foes(self.me, *j)).map(|(_, f)| f).filter(|f| f.alive && away(f) < 150.0).min_by(|a, b| away(a).total_cmp(&away(b))))?;
        let (from, to) = (me.chest(), he.chest());
        let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let far = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.1);
        Some(far > 1.5 && self.first_for_feet(from, d.map(|v| v / far), 1.5) < 1.5)
    }

    fn move_zone(&mut self) {
        if self.phase_left > 0 {
            self.phase_left -= 1;
            if self.shrinking {
                let part = 1.0 - self.phase_left as f32 / self.shrink_steps() as f32;
                let mix = |a: f32, b: f32| a + (b - a) * part;
                let (a, b) = (self.from_zone, self.next_zone);
                self.zone = Zone { x: mix(a.x, b.x), z: mix(a.z, b.z), r: mix(a.r, b.r) };
            }
            return;
        }
        if self.shrinking {
            self.zone = self.next_zone;
            self.phase += 1;
            self.shrinking = false;
            self.phase_left = if self.config.like { real::ZONES[(self.phase as usize).min(8)].0 * STEPS_PER_S } else { (self.config.first_wait_s * 0.6 / STEP_S) as u32 };
            self.next_zone = self.smaller_zone();
        } else {
            self.from_zone = self.zone;
            self.shrinking = true;
            self.phase_left = self.shrink_steps();
        }
    }

    /// Tests only: the next zone is reached at once.
    #[cfg(test)]
    pub(super) fn next_phase(&mut self) {
        self.zone = self.next_zone;
        self.phase += 1;
        self.next_zone = self.smaller_zone();
    }

    pub(super) fn shrink_steps(&self) -> u32 {
        if self.config.like {
            return real::ZONES[(self.phase as usize).min(8)].1 * STEPS_PER_S;
        }
        (self.config.first_wait_s * 0.8 / STEP_S) as u32
    }

    /// What passes by itself for everyone: the zone's harm, reloading, healing, recoil.
    fn wear(&mut self, i: usize) {
        let harm = if self.config.real { real::ZONE_HARM[(self.phase as usize).min(8)] } else { [0.6, 1.0, 2.0, 4.0, 7.0, 11.0][(self.phase as usize).min(5)] } * STEP_S;
        let full = if self.config.real { 100.0 } else { 80.0 };
        let bodies = self.has_bodies();
        if self.config.close {
            // Up or down in a fifth of a second.
            let to = self.raises(i);
            let f = &mut self.fighters[i];
            f.raised += (to - f.raised).clamp(-STEP_S / 0.2, STEP_S / 0.2 * f.arms.quick());
        }
        let f = &mut self.fighters[i];
        if !f.alive {
            return;
        }
        self.lands_on(i);
        self.tires(i);
        self.sways(i);
        if self.has_magazines(i) {
            self.in_his_seat(i, |b| { b.sorts_magazines(i); b.presses_rounds(i); });
        }
        let f = &mut self.fighters[i];
        f.cooldown = f.cooldown.saturating_sub(1);
        f.flash_left = f.flash_left.saturating_sub(1);
        f.blind = f.blind.saturating_sub(1);
        f.recoil *= 0.85;
        f.kit.change = f.kit.change.saturating_sub(1);
        let throws = f.throw_left == 1;
        f.throw_left = f.throw_left.saturating_sub(1);
        if f.reload_left > 0 {
            f.reload_left -= 1;
            if f.reload_left == 0 && f.mags.taking.is_some() {
                self.in_his_seat(i, |b| b.magazine_is_in(i));
            } else if f.reload_left == 0 {
                let taken = f.kit.parts.holds(f.gun).saturating_sub(f.mag).min(f.spare);
                f.mag += taken;
                f.spare -= taken;
            }
        }
        let f = &mut self.fighters[i];
        let treated = bodies && f.heal_left == 1;
        if f.heal_left > 0 {
            f.heal_left -= 1;
            if f.heal_left == 0 && f.medkits > 0 && !bodies {
                f.medkits -= 1;
                f.health = f.health.max(full);
            }
        }
        if treated {
            // With what is in his own bag.
            if self.is_a_player(i) { self.in_his_seat(i, |b| b.is_treated(i)) } else { self.is_treated(i) }
        }
        let f = &mut self.fighters[i];
        // Over an edge it falls.
        let (swims, x, y, z) = (f.swims, f.x, f.y, f.z);
        if !swims && !self.is_in_the_air(i) {
            let carried = self.support(x, z, y);
            if self.fighters[i].vault.is_some() {
                self.fighters[i].falls = 0.0;
            } else if y - carried > 0.05 {
                self.fighters[i].falls += 9.8 * STEP_S;
                self.fighters[i].flies += u32::from(self.config.close);
                self.fighters[i].y = (y - self.fighters[i].falls * STEP_S).max(carried);
            } else {
                // Down from the upper floor nobody is hurt; from higher up more and more.
                let fast = self.fighters[i].falls;
                let harm = ((fast - UNHURT) * 9.0).max(0.0);
                self.fighters[i].falls = 0.0;
                if fast > 0.0 {
                    self.comes_down(i, fast);
                }
                if harm > 0.0 {
                    let harm = self.body_falls(i, harm);
                    self.fighters[i].health -= harm;
                    if i == self.me {
                        self.hurt_mark = 0;
                    }
                    if self.fighters[i].health <= 0.0 {
                        self.fall(i, DeathCause::Fall);
                        return;
                    }
                }
            }
        }
        let f = &mut self.fighters[i];
        if self.zone.outside(f.x, f.z) > 0.0 {
            f.health -= harm;
            if f.health <= 0.0 {
                self.fall(i, DeathCause::Zone);
                return;
            }
        }
        if throws {
            self.throw(i);
        }
    }

    /// Somebody is made to fall where he stands: for pictures of it.
    pub fn fells(&mut self, i: usize) {
        self.fall(i, DeathCause::Shot);
    }

    pub(super) fn fall(&mut self, i: usize, cause: DeathCause) {
        if !self.fighters[i].alive {
            return;
        }
        let (place, step) = (self.alive(), self.step);
        let f = &mut self.fighters[i];
        (f.alive, f.health, f.place, f.died_of, f.fell) = (false, 0.0, place, Some(cause), Some(step));
        if self.config.close && (f.vault.take().is_some() || f.flies > 0) {
            // Nobody stays hanging in the air or on a sill.
            let (x, y, z) = (f.x, f.y, f.z);
            self.fighters[i].y = self.support(x, z, y);
        }
        let f = &mut self.fighters[i];
        let (x, y, z, armed, spare, gun) = (f.x, f.y, f.z, f.armed, f.spare, f.gun);
        let sorts = f.rounds_by_calibre();
        if self.has_kits() {
            self.leaves_guns(i);
        } else if armed {
            self.loot.push(Loot { kind: LootKind::Rifle, x, y, z, taken: false, gun });
        }
        // Another kind than the usual one is no use to the others: it lies there for a bag (rounds.rs).
        let kind = self.raid.as_ref().filter(|_| !self.in_works()).and_then(|r| r.kinds.get(i).copied()).filter(|k| *k != super::rounds::PLAIN);
        if let Some((kind, r)) = kind.zip(self.raid.as_mut()) {
            let left = spare.min(super::wares::CARTON_HOLDS) as u8;
            if left > 0 {
                r.lying.push(super::raid::Lies { ware: super::wares::carton(kind, gun), at: [x + 0.4, y, z], found: true, left, taken: false });
            }
        } else if self.counts_calibres(i) {
            for (k, _) in sorts.into_iter().enumerate().filter(|s| s.1 > 0) {
                self.loot.push(Loot { kind: LootKind::Ammo, x: x + 0.4, y, z: z + 0.25 * k as f32, taken: false, gun: k as u8 });
            }
        } else if spare > 0 {
            // Of a player with a bag: those at hand are for the gun in his hands.
            let gun = if self.rounds_have_a_gun() && !self.in_works() { gun } else { 0 };
            self.loot.push(Loot { kind: LootKind::Ammo, x: x + 0.4, y, z, taken: false, gun });
        }
        self.leaves_armour(i);
    }

    /// Where the picture is taken from. Behind the shoulder as far as walls let it. Read off four moments of a match
    /// on Sanhok (youtube FDtiWkOv27E at 150, 260, 420 and 640 s): 2.7 m back, 0.3 m aside, and 0.4 m above the eye, so that its own head stands
    /// below the middle of the picture. Within a few tenths.
    pub fn camera(&self) -> [f32; 3] {
        self.camera_aloft(Self::camera_on_foot).unwrap_or_else(|| self.camera_on_foot())
    }

    fn camera_on_foot(&self) -> [f32; 3] {
        let me = &self.fighters[self.me];
        let eye = me.eye();
        if let Some(d) = self.sees_from_above() {
            return d.at;
        }
        if !self.third || self.aiming || self.drives.is_some() || self.air.is_some() || !me.alive {
            return eye;
        }
        // It does not roll with him, and stands on the side he leans to.
        let eye = [me.x, me.y + me.eye_high() - me.dips(), me.z];
        let yaw = me.yaw + self.looks_aside;
        let (to, back) = (self.camera_aside(), heading(yaw + std::f32::consts::PI, -me.pitch));
        let side = [yaw.cos() * to.signum(), 0.0, -yaw.sin() * to.signum()];
        let aside = (self.first_solid(eye, side, to.abs() + 0.2) - 0.2).clamp(0.0, to.abs());
        let up = (self.first_solid(eye, [0.0, 1.0, 0.0], 0.6) - 0.2).clamp(0.0, 0.4);
        let from = [eye[0] + side[0] * aside, eye[1] + up, eye[2] + side[2] * aside];
        let far = (self.first_block(from, back, 2.95) - 0.25).clamp(0.0, 2.7);
        [from[0] + back[0] * far, from[1] + back[1] * far, from[2] + back[2] * far]
    }

    /// Yaw and pitch of a round of the player: to what the cross in the middle of the picture lies on. From behind the shoulder that is not
    /// straight on from the eye.
    pub(super) fn to_the_cross(&self) -> (f32, f32) {
        let me = &self.fighters[self.me];
        let (eye, cam) = (me.eye(), self.camera());
        // By the rules of the old island, and with the head turned aside, it goes where the body looks.
        if cam == eye || !self.config.real || self.looks_aside != 0.0 {
            return (me.yaw, me.pitch);
        }
        let d = heading(me.yaw, me.pitch);
        let wall = self.first_block(cam, d, 400.0);
        let far = self.others().filter(|f| f.alive).filter_map(|f| hits(cam, d, f)).map(|(t, _)| t).fold(wall, f32::min);
        let to = [cam[0] + d[0] * far - eye[0], cam[1] + d[1] * far - eye[1], cam[2] + d[2] * far - eye[2]];
        // What stands between the camera and itself is no mark.
        if to[0] * d[0] + to[1] * d[1] + to[2] * d[2] < 1.0 {
            return (me.yaw, me.pitch);
        }
        (to[0].atan2(to[2]), (to[1] / to[0].hypot(to[2])).atan())
    }

    /// `m` opens and closes the map; the wheel draws a big one nearer and farther.
    pub(super) fn turn_map(&mut self, input: &StepInput) {
        self.map_open ^= self.pressed(input, "m");
        if self.map_open && input.scroll != 0 {
            self.map_near = input.scroll > 0 && self.config.size_m > MAP_NEAR_M;
        }
    }

    /// Which square of the big map is drawn when it is near: numbers from the south-west, half a square apart.
    pub fn tile(&self) -> (u32, u32) {
        let half = MAP_NEAR_M / 2.0;
        let of = |v: f32| ((v / half - 0.5).floor().max(0.0) as u32).min((self.config.size_m / half) as u32 - 2);
        (of(self.fighters[self.me].x), of(self.fighters[self.me].z))
    }

    pub(super) fn pressed(&self, input: &StepInput, key: &str) -> bool {
        input.has(key) && !self.held.iter().any(|k| k == key)
    }

    fn play(&mut self, input: &StepInput) {
        if self.flies_the_drone(input) {
            return;
        }
        self.wire_keys(input);
        self.follow_keys(input);
        let (crouch, prone) = (self.pressed(input, "c"), self.pressed(input, "z"));
        self.turn_map(input);
        let (mut reload, mut pick, mut heal) = (self.pressed(input, "r"), self.pressed(input, "f"), self.pressed(input, "7"));
        if self.config.like {
            let beside = |k: &str| input.has(k) || self.held.iter().any(|h| h == k);
            let lost = beside("LeftControl") || beside("LeftAlt");
            (reload, pick) = (reload && !lost && !self.pin_out, pick && !lost);
            let held = input.has("GraveAccent") && !lost;
            let direct = heal && !lost && self.config.official_screen;
            self.picked = held && (self.picked || input.dx != 0 || input.dy != 0) || !held && self.picked;
            heal = direct || !held && self.wheel >= super::like::WHEEL_STEPS && (self.picked || !self.config.official_screen);
            self.picked &= held;
            self.wheel = if held { self.wheel + 1 } else { 0 };
        }
        let right = input.presses("1") && self.to_throw.is_none();
        if (self.third || self.config.official_screen) && self.config.real {
            if !right && (1..=TAP).contains(&self.right_for) {
                self.sights = !self.sights;
            }
            (self.right_for, self.shouldered) = (if right { self.right_for + 1 } else { 0 }, right && !self.sights);
            self.aiming = self.sights && self.to_throw.is_none();
        } else {
            (self.right_for, self.shouldered, self.sights) = (0, false, false);
            self.aiming = right;
        }
        // Through sights that stay up the hand is as slow and the feet are too.
        let steadies = input.presses("1") || self.aiming || self.shouldered;
        let zoom = if steadies { 0.5 } else { 1.0 };
        let breathes = self.has_breath(self.me);
        let me = &mut self.fighters[self.me];
        self.aims_for = if self.aiming { self.aims_for + 1 } else { 0 };
        if input.has("LeftAlt") {
            self.looks_aside = (self.looks_aside + input.dx as f32 * RAD_PER_COUNT).clamp(-2.4, 2.4);
        } else {
            self.looks_aside = 0.0;
            me.yaw += input.dx as f32 * RAD_PER_COUNT * zoom * me.answers();
        }
        me.pitch = (me.pitch - input.dy as f32 * RAD_PER_COUNT * zoom * me.answers()).clamp(-1.3, 1.3);
        me.arms.drawn_down(input.dy as f32 * RAD_PER_COUNT * zoom);
        me.arms.holds = self.config.handling && steadies && breathes && input.has("LeftShift");
        if crouch {
            me.stance = if me.stance == 1 { 0 } else { 1 };
        }
        if prone {
            me.stance = if me.stance == 2 { 0 } else { 2 };
        }
        let along = f32::from(input.has("w")) - f32::from(input.has("s"));
        let aside = f32::from(input.has("d")) - f32::from(input.has("a"));
        let (speeds, sprint, slow) = if self.config.real { (real::SPEED, if me.armed { real::SPRINT_ARMED } else { real::SPRINT }, real::WALK) } else { (SPEED, SPRINT, WALK_SLOWLY) };
        let sprints = !input.has("LeftControl") && input.has("LeftShift") && along > 0.0 && me.stance == 0 && !steadies;
        let speed = if input.has("LeftControl") {
            slow.min(speeds[me.stance])
        } else if sprints {
            sprint
        } else {
            speeds[me.stance]
        };
        let before = (me.x, me.z);
        let to = self.leaning_keys(input, sprints);
        self.leans(self.me, to);
        self.tally.leaned += u32::from(self.fighters[self.me].lean.abs() >= 0.5);
        if self.fighters[self.me].boots.kick.is_some() {
            // Till his foot is down again he does nothing else.
            return;
        }
        if self.vaults_on(self.me) || self.pressed(input, "Space") && self.vault(self.me) {
            return;
        }
        let me = &mut self.fighters[self.me];
        if along != 0.0 || aside != 0.0 {
            let way = me.yaw + aside.atan2(along);
            me.heal_left = 0;
            self.walk(self.me, way, speed);
            let me = &self.fighters[self.me];
            let gone = (me.x - before.0).hypot(me.z - before.1);
            self.tally.walked += gone;
            self.tally.stuck += u32::from(gone < self.has_got_to(self.me, speed) * STEP_S * 0.2);
        } else {
            me.moving = false;
        }
        if reload {
            self.fighters[self.me].mags.hastes = input.has("LeftShift");
            self.reload(self.me);
        }
        for (key, kind) in [(super::survivor::asks::CALLS, SoundKind::Call), (super::survivor::asks::ANSWERS, SoundKind::Answer)] {
            if self.pressed(input, key) {
                let at = self.fighters[self.me].eye();
                self.sound(kind, self.me, at);
            }
        }
        let heal = heal && !self.treats_himself();
        if heal && self.fighters[self.me].medkits > 0 && self.fighters[self.me].health < 80.0 && self.fighters[self.me].heal_left == 0 {
            self.fighters[self.me].heal_left = if self.config.real { real::HEAL_STEPS } else { HEAL_STEPS };
        }
        let pick = pick && !self.raid_takes();
        self.raid_keys(input);
        // With the key for haste held the door comes before what lies at the feet.
        let hastes = self.config.kicks_doors && input.has("LeftShift");
        if pick && hastes && self.door_before(self.me).filter(|d| self.is_shut(*d)).is_some_and(|d| self.kicks_in(self.me, d)) {
        } else if pick {
            // What lies at the feet comes before the car beside it.
            let before = self.tally.picked;
            self.pick_up(self.me);
            if self.tally.picked == before {
                match self.door_before(self.me) {
                    Some(door) => self.turns_door(self.me, door),
                    None => self.drives = self.car_near(),
                }
            }
        }
        for (key, kind) in [("5", LootKind::Grenade), ("6", LootKind::Smoke), ("8", LootKind::Stun)] {
            if !self.config.like && self.pressed(input, key) {
                self.pull_pin(self.me, kind);
            }
        }
        if self.config.like {
            self.takes_and_throws(input);
        }
        self.kit_keys(input);
        let goes_on = real::GUNS[self.fighters[self.me].gun as usize].auto || !self.shot_held;
        self.shot_held = input.presses("0");
        if input.presses("0") && self.to_throw.is_none() && goes_on {
            // The sights come up in a quarter of a second.
            let does = self.fighters[self.me].does();
            let up = !self.config.official_screen || self.aims_for > self.fighters[self.me].sights_up() + self.fighters[self.me].arms.late();
            let spread = STRAYS[if self.aiming && up { 2 } else if self.aiming || self.shouldered { u32::from(self.fighters[self.me].arms.is_up()) as usize } else { 0 }] * does.strays * if self.aiming && up { 1.0 } else { does.blind } * self.blind_strays(self.me) * self.fighters[self.me].arms.hasty(self.config.inertia);
            let goes = ["w", "a", "s", "d"].iter().any(|k| input.has(k));
            let stance = self.fighters[self.me].stance;
            if !self.config.close {
                self.fire(self.me, spread);
            } else if !(goes && stance == 2) {
                // Who crawls has both hands on the ground. Assumed.
                let pace = if !goes { 1.0 } else if sprints && !self.fighters[self.me].arms.spent { RUNNING } else { WALKING };
                self.fire(self.me, spread * STEADY[stance] * pace);
            }
        }
    }

    /// `5` takes something to throw, again `5` the next kind, `1`, `2` and `x` put it away. The pin comes out as the left button goes down
    /// and it flies as the button is let go; the fuse of a grenade begins then.
    fn takes_and_throws(&mut self, input: &StepInput) {
        const KINDS: [LootKind; 3] = [LootKind::Grenade, LootKind::Smoke, LootKind::Stun];
        let me = &self.fighters[self.me];
        let has = |k: LootKind| match k {
            LootKind::Smoke => me.smokes > 0,
            LootKind::Stun => me.stuns > 0,
            _ => me.grenades > 0,
        };
        if self.pressed(input, "5") && !self.pin_out {
            let from = self.to_throw.and_then(|k| KINDS.iter().position(|o| *o == k)).map_or(0, |i| i + 1);
            self.to_throw = (0..3).map(|i| KINDS[(from + i) % 3]).find(|k| has(*k));
        }
        if ["1", "2", "x"].iter().any(|k| self.pressed(input, k)) && self.burnt.is_none() {
            (self.to_throw, self.pin_out) = (None, false);
        }
        let Some(kind) = self.to_throw else { return };
        if let Some(burnt) = self.burnt.filter(|_| self.pin_out).map(|b| b + 1) {
            self.burnt = Some(burnt);
            if burnt >= self.fuse(kind) {
                // Held for too long.
                self.burnt = None;
                let f = &mut self.fighters[self.me];
                if kind == LootKind::Stun { f.stuns -= 1 } else { f.grenades -= 1 }
                let mut g = self.leaves_the_hand(self.me, kind, self.fighters[self.me].yaw, 0.0, 0.0);
                g.left = 1;
                self.flying.push(g);
                (self.to_throw, self.pin_out) = (None, false);
                return;
            }
        } else if self.pin_out && kind != LootKind::Smoke && self.config.real && self.pressed(input, "r") {
            self.burnt = Some(0);
        }
        if input.presses("0") && !self.pin_out {
            self.pin_out = true;
            let at = self.fighters[self.me].chest();
            self.sound(SoundKind::Pin, self.me, at);
        } else if !input.presses("0") && self.pin_out {
            let f = &mut self.fighters[self.me];
            match kind {
                LootKind::Smoke => f.smokes -= 1,
                LootKind::Stun => f.stuns -= 1,
                _ => f.grenades -= 1,
            }
            // It leaves the hand 0.4 s after the button.
            // With a bent arm from below, where there is little room: half as fast. Only on our own field.
            let hard = if self.config.inertia && input.has("LeftControl") { super::throw_plans::SOFT } else { 1.0 };
            (f.in_hand, f.throw_left, f.throw_hard, f.heal_left) = (kind, THROWN_IN, hard, 0);
            (self.to_throw, self.pin_out) = (None, false);
        }
    }

    /// The pin is heard, the grenade leaves the hand a moment later and bursts four and a half seconds after the pin.
    pub(super) fn pull_pin(&mut self, i: usize, kind: LootKind) {
        let f = &mut self.fighters[i];
        let has = match kind {
            LootKind::Smoke => &mut f.smokes,
            LootKind::Stun => &mut f.stuns,
            _ => &mut f.grenades,
        };
        if *has > 0 && f.throw_left == 0 && !f.swims {
            *has -= 1;
            (f.in_hand, f.throw_left, f.heal_left) = (kind, THROW_AFTER, 0);
            let at = f.chest();
            self.sound(SoundKind::Pin, i, at);
        }
    }

    fn throw(&mut self, i: usize) {
        let f = &self.fighters[i];
        let mut g = self.leaves_the_hand(i, f.in_hand, f.yaw, f.pitch, f.throw_hard);
        if i == self.me {
            // It burnt on while the arm went forward.
            if let Some(burnt) = self.burnt.take() {
                g.left = g.left.saturating_sub(burnt + THROWN_IN).max(1);
            }
        }
        let flight = std::mem::take(&mut self.fighters[i].throw_flight);
        if flight > 0 {
            g.left = g.left.min(flight);
        }
        self.flying.push(g);
    }

    fn leaves_the_hand(&self, i: usize, kind: LootKind, yaw: f32, pitch: f32, hard: f32) -> Flying {
        let f = &self.fighters[i];
        let (fast, lift) = if self.config.real { REAL_THROW } else { THROW };
        let mut speed = heading(yaw, (pitch + lift).min(1.2)).map(|v| v * fast * hard);
        if self.config.real {
            let at = |ago: u64| f.trail[(self.step.saturating_sub(ago) % TRAIL as u64) as usize];
            let (now, then) = (at(1), at(4));
            speed[0] += (now.0 - then.0) / (3.0 * STEP_S) * TAKES_ALONG;
            speed[2] += (now.1 - then.1) / (3.0 * STEP_S) * TAKES_ALONG;
        }
        Flying { kind, at: f.eye(), speed, left: self.fuse(kind), by: i, touched: false, flown: 0 }
    }

    /// How far a throw goes at the pitch the bots use.
    pub(super) fn throws_to(&self) -> f32 {
        if self.config.real { 41.0 } else { 29.0 }
    }

    /// Steps from the hand to the burst, if nothing is touched. Smoke comes a second after it left the hand.
    fn fuse(&self, kind: LootKind) -> u32 {
        match kind {
            LootKind::Smoke => 36,
            _ if self.config.real => REAL_FUSE,
            LootKind::Stun => 75,
            _ => FUSE - THROW_AFTER,
        }
    }

    /// One step of what was thrown.
    fn flight(&self, g: &mut Flying) {
        let touched = g.touched;
        self.moves(g);
        g.left -= 1;
        g.flown += 1;
        if g.touched && !touched && g.kind == LootKind::Stun && self.config.real {
            g.left = g.left.min(STUN_AFTER_TOUCH);
        }
    }

    fn moves(&self, g: &mut Flying) {
        g.speed[1] -= 9.8 * STEP_S;
        let speed = (g.speed[0] * g.speed[0] + g.speed[1] * g.speed[1] + g.speed[2] * g.speed[2]).sqrt();
        let way = speed * STEP_S;
        if speed > 0.5 {
            let d = g.speed.map(|v| v / speed);
            if self.config.inertia && self.first_solid(g.at, d, way + 0.1) < way + 0.1 {
                // As a ball off a wall: only what went into it comes back, and that with less than half of its speed.
                g.touched = true;
                let into: [bool; 3] = std::array::from_fn(|k| { let mut d = [0.0; 3]; d[k] = g.speed[k].signum(); let m = g.speed[k].abs() * STEP_S + 0.12; g.speed[k].abs() > 1e-3 && self.first_solid(g.at, d, m) < m });
                // Something round or a corner throws it back the way it came.
                g.speed = if into == [false; 3] { g.speed.map(|v| -v * 0.3) } else { std::array::from_fn(|k| if into[k] { -g.speed[k] * super::throw_plans::BACK } else { g.speed[k] * super::throw_plans::ALONG }) };
            } else if self.first_solid(g.at, d, way + 0.1) < way + 0.1 {
                // Off a wall it drops and rolls out.
                g.touched = true;
                g.speed = [-g.speed[0] * 0.25, g.speed[1].min(0.0) * 0.3, -g.speed[2] * 0.25];
            } else {
                g.at = [g.at[0] + g.speed[0] * STEP_S, g.at[1] + g.speed[1] * STEP_S, g.at[2] + g.speed[2] * STEP_S];
            }
        }
        let ground = self.lies_at(g.at[0], g.at[2], g.at[1]) + 0.05;
        if g.at[1] < ground {
            g.at[1] = ground;
            g.touched = true;
            g.speed = if self.config.inertia { super::throw_plans::off_the_floor(g.speed) } else { [g.speed[0] * 0.55, 0.0, g.speed[2] * 0.55] };
        }
    }

    /// Where something bursts that is thrown so.
    pub(super) fn flies_to(&self, i: usize, kind: LootKind, yaw: f32, pitch: f32) -> [f32; 3] {
        let mut g = self.leaves_the_hand(i, kind, yaw, pitch, 1.0);
        while g.left > 0 {
            self.flight(&mut g);
        }
        g.at
    }

    /// The way of a throw, step by step, until its fuse would end.
    pub(super) fn way_of_a_throw(&self, i: usize, kind: LootKind, yaw: f32, pitch: f32) -> Vec<[f32; 3]> {
        self.way_of_a_throw_so(i, kind, yaw, pitch, 1.0)
    }

    /// The same of an arm that throws so hard.
    pub(super) fn way_of_a_throw_so(&self, i: usize, kind: LootKind, yaw: f32, pitch: f32, hard: f32) -> Vec<[f32; 3]> {
        let mut g = self.leaves_the_hand(i, kind, yaw, pitch, hard);
        let mut way = Vec::new();
        while g.left > 0 {
            self.flight(&mut g);
            way.push(g.at);
        }
        way
    }

    fn fly(&mut self) {
        self.fly_bullets();
        let mut flying = std::mem::take(&mut self.flying);
        flying.retain_mut(|g| {
            let from = g.at;
            self.flight(g);
            let way = [g.at[0] - from[0], g.at[1] - from[1], g.at[2] - from[2]];
            let long = (way[0] * way[0] + way[1] * way[1] + way[2] * way[2]).sqrt();
            if long > 1e-3 {
                let whole = self.broken.len();
                self.breaks_panes(from, way.map(|v| v / long), long, g.by);
                if self.broken.len() > whole {
                    g.speed = g.speed.map(|v| v * 0.6);
                }
            }
            if g.left == 0 {
                self.burst(*g);
            }
            g.left > 0
        });
        self.flying = flying;
        self.clouds.iter_mut().for_each(|c| c.age += 1);
        self.clouds.retain(|c| c.age < CLOUD_STEPS);
    }

    fn burst(&mut self, g: Flying) {
        let at = [g.at[0], g.at[1] + 0.3, g.at[2]];
        if g.by == self.me && (std::env::var_os("BATTLE_TRACE").is_some() || std::env::var_os("BATTLE_MATES").is_some()) {
            let near = self.others().filter(|f| f.alive).min_by(|a, b| (a.x - at[0]).hypot(a.z - at[2]).total_cmp(&(b.x - at[0]).hypot(b.z - at[2])));
            if let Some(f) = near {
                eprintln!("[BATTLE BURST] t{} {:?} at {:.2},{:.2} {:.1} m beside the nearest and {:.1} m up, {}", self.step, g.kind, at[0], at[2], (f.x - at[0]).hypot(f.z - at[2]), at[1] - f.y, if self.blocked(at, f.chest()) { "something between" } else { "nothing between" });
            }
        }
        if g.kind == LootKind::Smoke {
            self.clouds.push(Cloud { at: [at[0], at[1] + 1.2, at[2]], age: 0 });
            return;
        }
        self.sound(SoundKind::Blast, g.by, at);
        if g.kind == LootKind::Stun {
            for j in 0..self.fighters.len() {
                let v = &self.fighters[j];
                let far = (v.x - at[0]).hypot(v.z - at[2]);
                if !v.alive || far > 20.0 {
                    continue;
                }
                if self.blocked(at, v.eye()) {
                    // Behind a table of the same room, or behind the wall of it.
                    if let Some(s) = self.stun_in_a_room(j, at) {
                        self.stuns(j, s);
                    }
                    continue;
                }
                // Within a hundred degrees of where it looks 5.5 s close by and one second at twenty metres; else at most three, near by.
                let before = turn_between(v.yaw, (at[0] - v.x).atan2(at[2] - v.z)).abs() < 0.873;
                // Between walls the light comes back from all of them and the bang is in his ears: who has turned away in time is not himself for a moment either. Assumed.
                let walls = if self.config.inertia && self.room_of(at).is_some() { 1.6 * (1.0 - far / 14.0).max(0.0) } else { 0.0 };
                let s = if let Some(s) = self.stun_in_a_room(j, at) { s } else if before { 5.5 - 4.5 * far / 20.0 } else if far < 6.5 { (3.0 * (1.0 - far / 6.5)).max(walls) } else { walls };
                self.stuns(j, s);
            }
            return;
        }
        self.blast_puts_out(at, g.by);
        self.blast_shakes(at);
        if self.config.drones {
            self.blast_meets_drones(at, g.by);
            self.blast_shakes_wires(at);
        }
        for j in 0..self.fighters.len() {
            let v = &self.fighters[j];
            let far = (v.x - at[0]).hypot(v.z - at[2]).hypot(v.chest()[1] - at[1]);
            let reach = if self.config.real { 10.0 } else { BLAST_M };
            if v.alive && far < reach && !self.blocked(at, v.chest()) {
                let harm = if self.config.real {
                    blast_at(far) * if self.config.armour_levels { v.lets_through() } else if !v.vest { 1.0 } else if v.vest_left > 0.0 { 0.6 } else { 0.8 } * if v.stance == 2 { 0.8 } else { 1.0 }
                } else {
                    150.0 * (1.0 - far / BLAST_M).powf(0.8)
                };
                self.hurt(j, g.by, harm);
                self.in_his_seat(j, |b| b.notes("blast", g.by, 0.0, harm));
            }
        }
    }

    /// Writes down for the scorer what came at the player.
    pub(super) fn notes(&mut self, what: &'static str, who: usize, misses: f32, harm: f32) {
        let (me, he) = (&self.fighters[self.me], &self.fighters[who]);
        let (dx, dz) = (he.x - me.x, he.z - me.z);
        let far = dx.hypot(dz);
        let at = |ago: u64| me.trail[(self.step.saturating_sub(ago) % TRAIL as u64) as usize];
        let (now, then) = (at(1), at(4));
        let across = ((now.0 - then.0) * dz - (now.1 - then.1) * dx).abs() / far.max(0.1) / (3.0 * STEP_S);
        let off = turn_between(me.yaw, dx.atan2(dz)).to_degrees();
        let note = UnderFire { step: self.step, what, who, off, far, misses, harm, health: me.health, stance: me.stance, across };
        self.under_fire.push(note);
    }

    /// Takes health from `j`; whoever falls counts for `by`, unless it was itself.
    pub(super) fn hurt(&mut self, j: usize, by: usize, harm: f32) {
        let harm = self.body_shakes(j, harm).min(self.fighters[j].health);
        self.fighters[j].health -= harm;
        self.fighters[j].heal_left = 0;
        self.costs_standing(j, by, harm, self.fighters[j].health <= 0.0);
        self.is_wronged(j, by);
        if by != j {
            self.in_his_seat(by, |b| {
                b.tally.damage += harm;
                b.hit_mark = 0;
            });
        }
        self.in_his_seat(j, |b| b.hurt_mark = 0);
        if self.fighters[j].health <= 0.0 {
            if by != j {
                self.fighters[by].kills += 1;
            }
            self.fall(j, DeathCause::Shot);
        }
    }

    pub(super) fn start_to_heal(&mut self, i: usize) {
        let f = &mut self.fighters[i];
        if f.medkits > 0 && f.health < 80.0 && f.heal_left == 0 {
            (f.heal_left, f.moving) = (if self.config.real { real::HEAL_STEPS } else { HEAL_STEPS }, false);
        }
    }

    pub(super) fn reload(&mut self, i: usize) {
        if self.has_magazines(i) {
            let (hurts, hastes) = (self.wounds_load(i), std::mem::take(&mut self.fighters[i].mags.hastes));
            return self.loads_a_magazine(i, hastes, |f| { let gun = real::GUNS[f.gun as usize]; (if f.mag == 0 { gun.reload_empty } else { gun.reload } as f32 * f.does().loads * hurts).round() as u32 });
        }
        self.empties_for_another_kind(i);
        let (close, hurts) = (self.config.close, self.wounds_load(i));
        let f = &mut self.fighters[i];
        // Every stroke of who swims breaks it off.
        if f.armed && f.reload_left == 0 && !(close && f.swims && f.moving) && f.kit.change == 0 && f.mag < f.kit.parts.holds(f.gun) && f.spare > 0 {
            let gun = real::GUNS[f.gun as usize];
            f.reload_left = if !self.config.real { RELOAD_STEPS } else if f.mag == 0 { gun.reload_empty } else { gun.reload };
            f.reload_left = (f.reload_left as f32 * f.does().loads * hurts).round() as u32;
            let ([x, y, z], empty) = (f.chest(), f.mag == 0);
            if i == self.me {
                self.tally.reloads += u32::from(empty);
            }
            self.sound(SoundKind::Reload, i, [x, y, z]);
        }
    }

    #[cfg(test)]
    pub(super) fn takes_what_lies_there(&mut self, i: usize) {
        self.pick_up(i);
    }

    fn pick_up(&mut self, i: usize) {
        if self.takes_up(i) {
            return;
        }
        let (x, z) = (self.fighters[i].x, self.fighters[i].z);
        let near = self.loot.iter().enumerate().filter(|(_, l)| l.in_reach_of(&self.fighters[i]) && self.wants(i, l) && !self.is_a_find(l)).map(|(n, l)| (n, (l.x - x).hypot(l.z - z)));
        // Rounds for no gun of his come last; a bot has left them already.
        let Some((n, _)) = near.min_by(|a, b| self.has_no_use(i, &self.loot[a.0]).cmp(&self.has_no_use(i, &self.loot[b.0])).then(a.1.total_cmp(&b.1))) else { return };
        self.loot[n].taken = true;
        if self.config.armour_levels {
            self.notes_armour(i, n);
            self.swaps_armour(i, self.loot[n]);
        }
        let calibres = self.counts_calibres(i);
        let f = &mut self.fighters[i];
        match self.loot[n].kind {
            LootKind::Ammo if calibres => f.gets_calibre(self.loot[n].gun, MAG),
            LootKind::Rifle if !f.armed => {
                f.gun = self.loot[n].gun;
                (f.armed, f.mag) = (true, real::GUNS[f.gun as usize].mag);
                if i == self.me {
                    self.tally.rifle = self.tally.rifle.or(Some(self.step));
                }
            }
            LootKind::Rifle | LootKind::Ammo => f.spare += MAG,
            LootKind::Vest | LootKind::Helmet if self.config.armour_levels => {}
            LootKind::Vest => (f.vest, f.vest_left) = (true, real::VEST),
            LootKind::Helmet => (f.helmet, f.helmet_left) = (true, real::HELMET),
            LootKind::Medkit => f.medkits += 1,
            LootKind::Grenade => f.grenades += 1,
            LootKind::Smoke => f.smokes += 1,
            LootKind::Stun => f.stuns += 1,
            LootKind::Scope => f.scope = true,
        }
        if i == self.me {
            self.tally.picked += 1;
        }
    }

    pub(super) fn has_picked(&mut self) {
        self.tally.picked += 1;
        self.tally.rifle = self.tally.rifle.or(self.fighters[self.me].armed.then_some(self.step));
    }

    pub(super) fn walk(&mut self, i: usize, way: f32, speed: f32) -> bool {
        let speed = self.wounds_slow(i, speed);
        let speed = self.legs_allow(i, speed) * self.fighters[i].pace() * self.burden(i);
        let speed = if self.fighters[i].swims { speed.min(if self.config.real { real::SWIM } else { SWIM }) } else { speed };
        let (pace, aside) = self.fighters[i].staggers(self.step);
        let (way, speed) = (way + aside, speed * pace);
        let (way, speed) = self.gathers(i, way, speed * self.is_held(i));
        self.meets_wire(i, [way.sin() * speed * STEP_S, way.cos() * speed * STEP_S], speed);
        self.steps_by(i, [way.sin() * speed * STEP_S, way.cos() * speed * STEP_S], speed)
    }

    /// The same to a very place, for who sets his feet with care: without a run-up, and without running out.
    pub(super) fn sets_his_feet(&mut self, i: usize, way: f32, speed: f32) -> bool {
        let inertia = std::mem::replace(&mut self.config.inertia, false);
        let goes = self.walk(i, way, speed);
        self.config.inertia = inertia;
        self.fighters[i].momentum = Default::default();
        goes
    }

    /// One step of so much, as far as walls, slopes and the others let him.
    pub(super) fn steps_by(&mut self, i: usize, [sx, sz]: [f32; 2], speed: f32) -> bool {
        let (x, z) = (self.fighters[i].x, self.fighters[i].z);
        let ground = self.land.height(x, z);
        let here = if self.fighters[i].swims { ground } else { self.fighters[i].y };
        // From paving and floors he steps from where his feet are: the land under a slab lies lower than the meadow beside it, and nobody came over that edge.
        let from = if self.raid.is_some() { ground.max(here) } else { ground };
        let climbs = |a: f32, b: f32| self.support(a, b, here) > self.land.height(a, b) + 0.01 || self.land.height(a, b) - from < TOO_STEEP * (a - x).hypot(b - z).max(1e-4) || self.land.swims(x, z);
        let to = [(x + sx, z + sz), (x + sx, z), (x, z + sz)].into_iter().find(|(x, z)| self.is_free_at(*x, *z, self.support(*x, *z, here)) && climbs(*x, *z) && !self.runs_into_a_mate(i, *x, *z));
        let swims = to.is_some_and(|(x, z)| self.land.swims(x, z));
        let height = to.map_or(here, |(x, z)| if swims { WATER - SWIMS_LOW } else { let to = self.support(x, z, here); if here - to > FALLS_FROM { here } else { to } });
        let f = &mut self.fighters[i];
        f.moving = to.is_some();
        let Some((nx, nz)) = to else {
            self.knocks(i, [x, here, z], [sx, sz], speed);
            self.came_to(i, [0.0; 2]);
            return false;
        };
        (f.x, f.y, f.z, f.swims) = (nx, height, nz, swims);
        if swims {
            (f.stance, f.reload_left) = (0, 0);
        }
        f.stride += (nx - x).hypot(nz - z);
        f.gone += (nx - x).hypot(nz - z);
        // Running feet are heard from far, crouched and slow ones hardly.
        let (reach, kind) = if speed > 3.5 { (2.1, SoundKind::Run) } else { (1.5, SoundKind::Walk) };
        if f.stride > reach {
            f.stride = 0.0;
            if speed > 1.0 && !swims {
                self.sound(kind, i, [nx, height + 0.05, nz]);
            }
        }
        if (nx - x - sx).abs() + (nz - z - sz).abs() > 1e-4 {
            self.knocks(i, [x, here, z], [sx, sz], speed);
        }
        self.came_to(i, [nx - x, nz - z]);
        true
    }

    /// Red edges for the player, and somebody to look for for a bot of the old kind.
    pub(super) fn is_hit(&mut self, j: usize, by: usize) {
        self.fighters[j].mind.hit_at = Some(self.step);
        self.in_his_seat(j, |b| b.hurt_mark = 0);
        if !self.is_a_player(j) && self.fighters[j].target.is_none() {
            (self.fighters[j].target, self.fighters[j].seen_for) = (Some(by), 0);
        }
    }

    pub(super) fn fire(&mut self, i: usize, spread: f32) {
        let f = &self.fighters[i];
        if !f.armed || f.swims || f.cooldown > 0 || f.reload_left > 0 || f.mag == 0 || f.kit.change > 0 || self.config.close && f.has_no_hand() {
            return;
        }
        if f.mags.pressing.is_some() {
            // First he lets go of magazine and carton.
            (self.fighters[i].mags.pressing, self.fighters[i].cooldown) = (None, STEPS_PER_S / 3);
            return;
        }
        let o = f.eye();
        let way = if i == self.me { self.to_the_cross() } else { (f.yaw, f.pitch) };
        let (a, b) = (self.rng.range_f32(-1.0, 1.0), self.rng.range_f32(-1.0, 1.0));
        let spread = spread + self.fighters[i].shoots_wide();
        let beside = self.points_beside(i);
        let f = &mut self.fighters[i];
        let way = (way.0 + beside[0], way.1 + beside[1]);
        let d = heading(way.0 + a * spread, way.1 + if i == self.me { 0.0 } else { f.recoil } + b * spread);
        let handling = self.config.handling;
        if i == self.me && !handling {
            f.pitch = (f.pitch + KICK * if self.config.close { CLIMBS[f.stance] } else { 1.0 }).min(1.3);
        }
        // Seven hundred rounds a minute are 2.57 steps from one to the next.
        let gun = real::GUNS[f.gun as usize];
        let at = |n: u32| (n as f32 * gun.every).round() as u32;
        let every = if self.config.real { at(f.mag + 1) - at(f.mag) } else { SHOT_EVERY };
        (f.cooldown, f.flash_left, f.heal_left) = (every, 2, 0);
        f.mag -= 1;
        f.recoil += if handling { 0.0 } else { 0.008 };
        f.fired_at = Some(self.step);
        if handling {
            self.kicks(i);
        }
        let muzzle = [o[0] + d[0] * 0.6, o[1], o[2] + d[2] * 0.6];
        self.sound(SoundKind::Shot, i, muzzle);
        if i == self.me {
            self.tally.shots += 1;
            self.tally.at_dead += u32::from(self.aims_at_dead(o, d));
            self.tally.first_shot.get_or_insert(self.step);
            self.tally.into_cover += u32::from(self.first_solid(o, d, 3.0) < 3.0 - 1e-3);
        }
        if self.config.real {
            let flies = self.flies(i);
            let power = self.power_of(i);
            self.bullets.push(real::Bullet::leaves(i, o, d, gun).of_its_class(flies, d).of_power(power));
            return;
        }
        let wall = self.first_for_rounds(o, d, 400.0);
        self.breaks_panes(o, d, wall, i);
        let struck = (0..self.fighters.len()).filter(|&j| j != i && self.fighters[j].alive).filter_map(|j| hits(o, d, &self.fighters[j]).map(|(t, head)| (t, j, head)));
        let struck = struck.min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((k, _)) = self.drone_in_the_way(o, d, wall).filter(|(_, t)| struck.is_none_or(|s| *t < s.0)) {
            return self.strikes_drone(k, i, gun.damage);
        }
        let Some((t, j, head)) = struck else { return };
        if t >= wall {
            return;
        }
        let v = &self.fighters[j];
        let mut harm = BODY_DAMAGE * (1.0 - (t / 600.0).min(0.5));
        harm *= if head { HEAD_TIMES * if v.helmet { 0.6 } else { 1.0 } } else if v.vest { 0.65 } else { 1.0 };
        let harm = harm.min(v.health);
        self.fighters[j].health -= harm;
        self.fighters[j].heal_left = 0;
        self.feels_hit(j, i);
        self.in_his_seat(i, |b| {
            b.tally.hits += 1;
            b.tally.damage += harm;
            b.hit_mark = 0;
        });
        self.in_his_seat(j, |b| b.hurt_mark = 0);
        if !self.is_a_player(j) && self.fighters[j].target.is_none() {
            (self.fighters[j].target, self.fighters[j].seen_for) = (Some(i), 0);
        }
        if self.fighters[j].health <= 0.0 {
            self.fighters[i].kills += 1;
            self.fall(j, DeathCause::Shot);
        }
    }

    /// Bodies that still lie there: which fighter, and the middle of its body.
    pub fn bodies(&self) -> impl Iterator<Item = (usize, [f32; 3])> + '_ {
        let lies = |f: &Fighter| f.fell.is_some_and(|at| self.step - at < BODY_LIES_STEPS);
        self.fighters.iter().enumerate().filter(move |(i, f)| *i != self.me && !f.alive && lies(f)).map(|(i, f)| (i, [f.x, f.y + 0.15, f.z]))
    }

    /// Whether a body or its box lies along this way, and nobody alive beside it.
    fn aims_at_dead(&self, o: [f32; 3], d: [f32; 3]) -> bool {
        let off = |at: [f32; 3], wide: f32| {
            let v = [at[0] - o[0], at[1] - o[1], at[2] - o[2]];
            let far = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(0.1);
            let along = ((v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / far).clamp(-1.0, 1.0);
            (far < 160.0 && !self.blocked(o, at)).then(|| along.acos() - (wide / far).atan())
        };
        let near = |at: [f32; 3], wide: f32, reach: f32| off(at, wide).is_some_and(|a| a < reach);
        let dead = self.others().filter(|f| f.fell.is_some_and(|at| self.step > at + u64::from(STEPS_PER_S))).any(|f| near([f.x, f.y + 0.2, f.z], 0.9, 0.012));
        dead && !self.others().any(|f| f.alive && near(f.chest(), 0.5, 0.06))
    }

    pub fn sees(&self, i: usize, j: usize, reach: f32) -> bool {
        let (a, b) = (&self.fighters[i], &self.fighters[j]);
        let (dx, dz) = (b.x - a.x, b.z - a.z);
        // Where things grow, they alone hide who ducks; on the bare island ducking hides by itself.
        dx.hypot(dz) < reach * if self.green.is_some() { 1.0 } else { [1.0, 0.75, 0.4][b.stance] }
            && turn_between(a.yaw, dx.atan2(dz)).abs() < 0.96
            && a.blind == 0
            && !self.is_in_the_air(i)
            && !self.is_in_the_air(j)
            && (!self.blocked(a.eye(), b.chest()) || b.lean.abs() > 0.3 && !self.blocked(a.eye(), b.eye()))
            && !self.smoke_hides(i, a.eye(), b.chest())
            && !self.in_the_green(a.eye(), b)
            && !self.is_lost_in_the_dark(i, j)
    }

    /// Whether it fired a moment ago: then leaves and grass do not hide it, neither from a bot nor in the picture.
    pub fn given_away(&self, who: &Fighter) -> bool {
        who.fired_at.is_some_and(|at| self.step.saturating_sub(at) < if who.kit.parts.0[super::kit::MUZZLE] > super::kit::COMPENSATOR { GIVEN_AWAY / 3 } else { GIVEN_AWAY })
    }

    /// Where the rifle of somebody goes to: 1 to his shoulder, 0 down.
    pub(super) fn raises(&self, i: usize) -> f32 {
        let f = &self.fighters[i];
        let aims = f.kit.change == 0 && self.holds_it_up(i).map_or_else(|| f.takes_aim(self.step) || self.config.inertia && f.armed && f.mind.waits_up, |up| f.armed && (up || f.flash_left > 0));
        super::figure::people::raises(self.seed, f, if self.is_a_player(i) { 0 } else { i }, aims, self.goes(i))
    }

    /// Which way and how fast somebody goes, when it is known.
    pub(super) fn goes(&self, i: usize) -> Option<(f32, f32)> {
        let f = &self.fighters[i];
        let (now, then) = (f.taken_to_be(self.step, 1, 0.0), f.taken_to_be(self.step, 4, 0.0));
        let (x, z) = (now.0 - then.0, now.1 - then.1);
        let speed = x.hypot(z) / (3.0 * STEP_S);
        // Set down somewhere else he did not go there.
        (f.moving && (0.3..9.0).contains(&speed) && (now.0 - f.x).hypot(now.1 - f.z) < 1.0).then(|| (x.atan2(z), speed))
    }

    /// What the picture has to know of somebody beyond what he says himself.
    pub(super) fn doing(&self, i: usize) -> super::figure::people::Doing {
        let f = &self.fighters[i];
        // Nobody fires from the hip.
        let raised = if f.flash_left > 0 { 1.0 } else { f.raised };
        super::figure::people::Doing { clock: self.step as f32 * STEP_S, raised, aloft: self.is_aloft(i), turned: self.body_turns(i), goes: self.goes(i), room: (f.stance == 2).then(|| self.room_behind(f)).flatten(), detailed: self.config.detailed, side: self.band_of(i), since_shot: f.fired_at.map(|at| self.step.saturating_sub(at) as u32).filter(|k| *k < 30) }
    }

    /// The side whose band somebody wears; 0: none.
    pub(super) fn band_of(&self, i: usize) -> u8 {
        if self.config.armbands { self.fighters[i].side } else { 0 }
    }

    /// How the ground rises a metre to the right and before somebody who looks along `yaw`; a floor of a house does not.
    pub(super) fn rise_under(&self, x: f32, y: f32, z: f32, yaw: f32) -> [f32; 2] {
        let h = |r: f32, u: f32| self.land.height(x + r * yaw.cos() + u * yaw.sin(), z - r * yaw.sin() + u * yaw.cos());
        if (h(0.0, 0.0) - y).abs() > 0.12 { [0.0; 2] } else { [(h(0.8, 0.0) - h(-0.8, 0.0)) / 1.6, (h(0.0, 0.8) - h(0.0, -0.8)) / 1.6].map(|v| v.clamp(-0.7, 0.7)) }
    }

    /// Of everybody who lies stretched out: how he lies there, for the rounds that meet him.
    fn they_lie(&mut self) {
        for i in 0..self.fighters.len() {
            let f = &self.fighters[i];
            if f.stance == 2 && f.stretched {
                let (rise, room) = (self.rise_under(f.x, f.y, f.z, f.yaw), self.room_behind(f).unwrap_or(-LIES_TO));
                (self.fighters[i].rise, self.fighters[i].room) = (rise, room);
            }
        }
    }

    /// How far behind somebody who lies the first thing stands that his legs would go into.
    fn room_behind(&self, f: &Fighter) -> Option<f32> {
        let (dx, dz) = (-f.yaw.sin(), -f.yaw.cos());
        let mut room = 1.4f32;
        self.along(f.x, f.z, dx, dz, 1.4, |ids, leaves| {
            for b in ids.iter().filter(|i| self.blocks[**i as usize].solid != Solid::Door || self.leaf_is_shut(**i)).map(|i| &self.blocks[*i as usize]).filter(|b| b.y[0] < f.y + 0.3 && b.y[1] > f.y + 0.15 && !(self.config.close && b.solid == Solid::Leaves)) {
                room = ray_box([f.x, f.y + 0.2, f.z], [dx, 0.0, dz], &Block { y: [f.y, f.y + 0.5], ..*b }).map_or(room, |t| room.min(t));
            }
            room <= leaves
        });
        (room < 1.4).then_some(room.max(0.5))
    }

    /// Whether leaves and grass hide all of somebody.
    pub fn in_the_green(&self, eye: [f32; 3], who: &Fighter) -> bool {
        !self.given_away(who) && self.green.as_ref().is_some_and(|g| g.hides(&self.land, eye, who.chest()) && g.hides(&self.land, eye, who.eye()))
    }

    /// Whether smoke hangs between two places, or about one of them.
    pub fn smoked(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        self.smoked_by(a, b, 1.0)
    }

    /// The same when only so much of every cloud hides anything.
    pub(super) fn smoked_by(&self, a: [f32; 3], b: [f32; 3], part: f32) -> bool {
        self.clouds.iter().any(|c| {
            let (d, m) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c.at[0] - a[0], c.at[1] - a[1], c.at[2] - a[2]]);
            let long = d.iter().map(|v| v * v).sum::<f32>().max(1e-6);
            let t = (d.iter().zip(&m).map(|(p, q)| p * q).sum::<f32>() / long).clamp(0.0, 1.0);
            let off = (0..3).map(|k| (m[k] - d[k] * t).powi(2)).sum::<f32>().sqrt();
            off < c.radius() * 0.85 * part
        })
    }

    /// A bot: loots until it has a rifle, keeps inside the zone, shoots at whom it sees after a moment.
    fn think(&mut self, i: usize) {
        if self.fighters[i].boots.kick.is_some() || self.vaults_on(i) {
            self.leans(i, 0.0);
            return;
        }
        self.bot_uses_kit(i);
        if self.bot_puts_a_lamp_out(i) {
            return;
        }
        if self.fighters[i].mind.level != Level::Old {
            self.think_with_skill(i);
            return;
        }
        if (self.step + i as u64) % 10 == 0 {
            self.look(i);
        }
        if let Some(j) = self.fighters[i].target.filter(|_| self.fighters[i].armed) {
            let [tx, ty, tz] = self.fighters[j].chest();
            let f = &mut self.fighters[i];
            let (dx, dz) = (tx - f.x, tz - f.z);
            let far = dx.hypot(dz).max(0.5);
            f.yaw += turn_between(f.yaw, dx.atan2(dz)).clamp(-0.12, 0.12);
            f.pitch = ((ty - f.eye()[1]) / far).atan();
            f.moving = false;
            f.seen_for += 1;
            let facing = turn_between(f.yaw, dx.atan2(dz)).abs() < 0.03;
            if f.mag == 0 {
                self.reload(i);
            } else if facing && f.seen_for > 24 && self.step % 6 < 3 {
                self.fire(i, 0.035);
            }
            return;
        }
        self.wander(i);
    }

    /// Goes for what it wants: a rifle, things, the zone.
    pub(super) fn wander(&mut self, i: usize) {
        if self.in_works() {
            return self.keeps_to_his_part(i);
        }
        if self.fighters[i].mind.level != Level::Old && (self.step + i as u64) % 45 == 0 {
            let f = &self.fighters[i];
            if self.next_zone.outside(f.goal.0, f.goal.1) > 0.0 && (f.armed || self.zone_clock_s().1 < self.config.first_wait_s * 0.5) {
                self.choose_goal(i);
            }
        }
        let f = &self.fighters[i];
        let goal = f.goal;
        let via = self.next_on_the_way(i, [goal.0, f.goal_y, goal.1]);
        let (dx, dz) = (via.0 - f.x, via.1 - f.z);
        if via == goal && dx.hypot(dz) < 0.7 {
            self.pick_up(i);
            self.choose_goal(i);
            return;
        }
        let hurry = self.zone.outside(f.x, f.z) > 0.0;
        let way = dx.atan2(dz);
        if self.vaults_on(i) {
            return;
        }
        let straight = way;
        let Some(way) = self.goes_through_a_door(i, way) else { return };
        let f = &self.fighters[i];
        let side = f.turn_side;
        self.fighters[i].yaw += turn_between(self.fighters[i].yaw, way).clamp(-0.15, 0.15);
        let speed = if hurry { SPRINT } else { SPEED[0] };
        if self.walk(i, way, speed) {
            let f = &self.fighters[i];
            // On its way to a door it may not come nearer at once.
            if way != straight || (via.0 - f.x).hypot(via.1 - f.z) < dx.hypot(dz) - self.has_got_to(i, speed) * STEP_S * 0.2 {
                return;
            }
        }
        if self.over_it(i, way) {
            return;
        }
        // Along the wall, and sometimes the other way round.
        self.walk(i, way + side * 1.7, speed);
        if self.rng.below(90) == 0 {
            self.fighters[i].turn_side = -side;
        }
        if self.rng.below(240) == 0 {
            self.choose_goal(i);
        }
    }

    fn look(&mut self, i: usize) {
        let f = &self.fighters[i];
        let near = |j: &usize| (self.fighters[*j].x - f.x).hypot(self.fighters[*j].z - f.z);
        let seen = (0..self.fighters.len()).filter(|&j| j != i && self.fighters[j].alive && near(&j) < 90.0 && self.sees(i, j, 90.0));
        let target = seen.min_by(|a, b| near(a).total_cmp(&near(b)));
        let f = &mut self.fighters[i];
        if f.target != target {
            (f.target, f.seen_for) = (target, 0);
        }
        // Someone who fights beside it is looked at.
        if target.is_none() {
            let (hx, hz) = (self.fighters[i].x, self.fighters[i].z);
            let near = |n: &&Noise| (n.at[0] - hx).hypot(n.at[2] - hz);
            let shot = self.noises.iter().filter(|n| n.kind == SoundKind::Shot && n.by != i && near(n) < 60.0).min_by(|a, b| near(a).total_cmp(&near(b)));
            if let Some((x, z)) = shot.map(|n| (n.at[0], n.at[2])) {
                let f = &mut self.fighters[i];
                f.yaw += turn_between(f.yaw, (x - f.x).atan2(z - f.z)).clamp(-0.8, 0.8);
            }
        }
        if (self.step + i as u64) % 150 == 0 {
            let f = &self.fighters[i];
            if self.next_zone.outside(f.goal.0, f.goal.1) > 0.0 && self.zone_clock_s().1 < self.config.first_wait_s * 0.5 {
                self.choose_goal(i);
            }
        }
    }

    fn choose_goal(&mut self, i: usize) {
        if let Some(at) = self.holds_the_house(i) {
            (self.fighters[i].goal, self.fighters[i].goal_y) = ((at[0], at[2]), at[1]);
            return;
        }
        let (x, z, armed) = { let f = &self.fighters[i]; (f.x, f.z, f.armed) };
        let locked = self.locked_houses();
        let shut_in = |x: f32, z: f32| locked.iter().any(|h| { let h = &self.houses[*h]; x > h.lo[0] && x < h.hi[0] && z > h.lo[1] && z < h.hi[1] });
        let safe = |l: &&Loot| !l.taken && self.next_zone.outside(l.x, l.z) == 0.0 && !shut_in(l.x, l.z);
        let wanted = |l: &&Loot| if armed { l.kind != LootKind::Rifle } else { l.kind == LootKind::Rifle };
        let found = self.loot.iter().filter(safe).filter(wanted).filter(|l| self.wants(i, l) && !self.has_no_use(i, l)).map(|l| (l, (l.x - x).hypot(l.z - z))).filter(|(_, d)| *d < 120.0).min_by(|a, b| a.1.total_cmp(&b.1));
        let found = found.map(|(l, far)| ((l.x, l.z, l.y), far));
        let found = self.worth_going_for(i, found.map_or(f32::INFINITY, |f| f.1)).map(|at| (at, 0.0)).or(found);
        let goal = match found {
            Some((at, _)) if self.next_zone.outside(x, z) == 0.0 || !armed => at,
            _ => {
                let (a, d) = (self.rng.range_f32(0.0, std::f32::consts::TAU), self.rng.next_f32().sqrt() * self.next_zone.r * 0.9);
                let (x, z) = (self.next_zone.x + a.cos() * d, self.next_zone.z + a.sin() * d);
                (x, z, self.land.surface(x, z))
            }
        };
        (self.fighters[i].goal, self.fighters[i].goal_y) = ((goal.0, goal.1), goal.2);
    }
}

/// Where a shot enters a fighter, and whether at the head.
pub(super) fn hits(o: [f32; 3], d: [f32; 3], f: &Fighter) -> Option<(f32, bool)> {
    let tall = f.tall() - f.dips();
    let lies = f.level() > 1.5;
    if f.leaning() != 0.0 {
        return match f.meets_leaning(o, d, tall) {
            (Some(h), Some(b)) => Some((h.min(b), h < b)),
            (Some(h), None) => Some((h, true)),
            (None, b) => b.map(|b| (b, false)),
        };
    }
    let half = if lies { 0.5 } else { BODY_R };
    let part = |y0: f32, y1: f32, r: f32| ray_box(o, d, &Block { lo: [f.x - r, f.z - r], hi: [f.x + r, f.z + r], y: [f.y + y0, f.y + y1], solid: Solid::Wall });
    let head = part(tall - HEAD_H, tall, 0.13);
    let body = if lies && f.stretched {
        // Turned to where he looks: shoulders, back and legs in one long box.
        let (sin, cos) = f.yaw.sin_cos();
        // On a slope he lies along it, as he is drawn.
        let turned = |v: [f32; 3]| { let (x, z) = (v[0] * cos - v[2] * sin, v[0] * sin + v[2] * cos); [x, v[1] - x * f.rise[0] - z * f.rise[1], z] };
        let from = turned([o[0] - f.x, o[1] - f.y, o[2] - f.z]);
        ray_box(from, turned(d), &Block { lo: [-0.27, LIES_TO.max(-f.room)], hi: [0.27, 0.2], y: [0.0, tall - HEAD_H], solid: Solid::Wall })
    } else {
        part(0.0, tall - HEAD_H, half)
    };
    match (head, body) {
        (Some(h), Some(b)) => Some((h.min(b), h < b)),
        (Some(h), None) => Some((h, true)),
        (None, b) => b.map(|b| (b, false)),
    }
}

/// Houses in the villages and a few alone, trees thick in the forests and thin elsewhere, rocks on the slopes.
fn lay_out(land: &Land, rng: &mut Rng, floors: bool, tall: bool) -> (Vec<Block>, Vec<Loot>, Vec<House>) {
    let mut houses = Vec::new();
    let size = land.size;
    let (mut blocks, mut loot, mut taken) = (Vec::new(), Vec::new(), Vec::<([f32; 2], f32)>::new());
    let mut homes: Vec<([f32; 2], f32, f32)> = Vec::new();
    let sides = |rng: &mut Rng| (rng.range_f32(8.0, 14.0), rng.range_f32(8.0, 14.0));
    for v in &land.villages {
        for _ in 0..(v.r * v.r / 120.0) as usize {
            let (w, d) = sides(rng);
            for _ in 0..12 {
                let (a, far) = (rng.range_f32(0.0, std::f32::consts::TAU), rng.next_f32().sqrt() * (v.r - 4.0));
                homes.push(([v.x + a.cos() * far, v.z + a.sin() * far], w, d));
                let last = homes[homes.len() - 1];
                if homes[..homes.len() - 1].iter().any(|h| (h.0[0] - last.0[0]).hypot(h.0[1] - last.0[1]) < (h.1.hypot(h.2) + w.hypot(d)) / 2.0 + 1.6) {
                    homes.pop();
                } else {
                    break;
                }
            }
        }
    }
    for _ in 0..(size * size / 30_000.0) as usize {
        let (w, d) = sides(rng);
        let at = [rng.range_f32(20.0, size - 20.0), rng.range_f32(20.0, size - 20.0)];
        let ground: Vec<f32> = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].iter().map(|(a, b)| land.height(at[0] + a * w / 2.0, at[1] + b * d / 2.0)).collect();
        let (low, high) = ground.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |a, h| (a.0.min(*h), a.1.max(*h)));
        if low > 1.0 && high - low < 0.9 && homes.iter().all(|h| (h.0[0] - at[0]).hypot(h.0[1] - at[1]) > 20.0) {
            homes.push((at, w, d));
        }
    }
    for (at, w, d) in homes {
        taken.push((at, w.hypot(d) / 2.0));
        let home = super::rooms::build(&mut blocks, rng, at, land.height(at[0], at[1]), [w, d], floors, tall);
        for _ in 0..4 + rng.below(4) {
            let kind = LootKind::ALL[[0, 0, 0, 1, 1, 1, 2, 3, 4, 5][rng.below(10) as usize]];
            let (x, z) = (at[0] + rng.range_f32(-w / 2.0 + 0.9, w / 2.0 - 0.9), at[1] + rng.range_f32(-d / 2.0 + 0.9, d / 2.0 - 0.9));
            // Of a house with two storeys every other thing lies above, unless there is the hole over the stairs.
            let above = home.floor + super::rooms::STOREY * if home.storeys > 2 && loot.len() % 4 == 0 { 2.0 } else { 1.0 };
            let lies = |b: &&Block| b.solid == Solid::Floor && (b.y[1] - above).abs() < 0.01 && x > b.lo[0] && x < b.hi[0] && z > b.lo[1] && z < b.hi[1];
            let y = if home.storeys > 1 && loot.len() % 2 == 0 && blocks.iter().rev().take(if home.storeys > 2 { 80 } else { 40 }).any(|b| lies(&b)) { above } else { land.surface(x, z) };
            loot.push(Loot { kind, x, y, z, taken: false, gun: 0 });
        }
        houses.push(home);
    }
    let homes = taken.len();
    // Who is near is looked up by squares of 16 m: on a big island there are tens of thousands.
    let square = |x: f32, z: f32| ((x / 16.0) as i32, (z / 16.0) as i32);
    let mut near: std::collections::HashMap<(i32, i32), Vec<usize>> = Default::default();
    for (i, (o, _)) in taken.iter().enumerate() {
        near.entry(square(o[0], o[1])).or_default().push(i);
    }
    for _ in 0..(size * size / 80.0) as usize {
        let (x, z) = (rng.range_f32(3.0, size - 3.0), rng.range_f32(3.0, size - 3.0));
        let (ground, cover) = (land.height(x, z), land.cover(x, z));
        let steep = (land.height(x + 2.0, z) - land.height(x - 2.0, z)).hypot(land.height(x, z + 2.0) - land.height(x, z - 2.0)) / 4.0;
        let (tree, rock) = match cover {
            _ if ground < 0.4 => (0.0, 0.0),
            Cover::Forest => (0.62, 0.05),
            Cover::Field => (0.1, if steep > 0.35 { 0.3 } else { 0.07 }),
            Cover::Sand => (0.05, 0.05),
            Cover::Village => (0.06, 0.0),
            Cover::Road => (0.0, 0.0),
        };
        let what = rng.next_f32();
        let r = if what < tree { rng.range_f32(0.16, 0.34) } else { rng.range_f32(0.5, 1.8) };
        let (sx, sz) = square(x, z);
        let spot = (-1..=1).flat_map(|a| (-1..=1).map(move |b| (sx + a, sz + b))).filter_map(|s| near.get(&s)).flatten().map(|i| (*i, &taken[*i])).all(|(i, (o, q))| (o[0] - x).abs() > 14.0 || (o[0] - x).hypot(o[1] - z) > r + q + if i < homes { 0.8 } else { 1.0 });
        if what >= tree + rock || !spot {
            continue;
        }
        near.entry((sx, sz)).or_default().push(taken.len());
        taken.push(([x, z], r));
        if what < tree {
            let high = rng.range_f32(5.0, 9.5);
            let wide = rng.range_f32(1.0, 2.1);
            blocks.push(Block { lo: [x - r, z - r], hi: [x + r, z + r], y: [ground - 0.6, ground + high * 0.7], solid: Solid::Trunk });
            blocks.push(Block { lo: [x - wide, z - wide], hi: [x + wide, z + wide], y: [ground + high * 0.45, ground + high], solid: Solid::Leaves });
        } else {
            blocks.push(Block { lo: [x - r, z - r * 0.8], hi: [x + r, z + r * 0.8], y: [ground - 1.0, ground + r * rng.range_f32(0.8, 1.3)], solid: Solid::Rock });
        }
    }
    (blocks, loot, houses)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small(seed: u64, bots: u32) -> Battle {
        Battle::new(seed, BattleConfig { size_m: 160.0, bots, first_wait_s: 20.0, ..BattleConfig::default() })
    }

    /// Two alone on a bare field, the other one straight ahead.
    fn field(far: f32) -> Battle {
        let mut b = small(1, 1);
        b.land = Arc::new(Land::flat(160.0));
        Arc::make_mut(&mut b.blocks).clear();
        Arc::make_mut(&mut b.grid).iter_mut().for_each(Vec::clear);
        (b.fighters[0].x, b.fighters[0].z, b.fighters[0].yaw) = (80.0, 60.0, 0.0);
        (b.fighters[1].x, b.fighters[1].z) = (80.0, 60.0 + far);
        (b.fighters[0].y, b.fighters[1].y) = (1.0, 1.0);
        (b.fighters[0].swims, b.fighters[1].swims) = (false, false);
        b
    }

    fn armed(f: &mut Fighter) {
        (f.armed, f.mag, f.spare) = (true, 30, 60);
    }

    #[test]
    fn the_same_seed_plays_the_same_match() {
        let play = || {
            let mut b = small(7, 20);
            let shown = b.act(&[StepInput::hold(&["w"], 90), StepInput { dx: 100, repeat: super::super::Repeat(5), ..Default::default() }]).unwrap();
            (shown.frame, shown.audio, format!("{:?}", b.truth()))
        };
        assert_eq!(play(), play());
    }

    #[test]
    fn smoke_hides_and_a_stun_grenade_blinds_who_looks_at_it() {
        let mut b = field(14.0);
        // Else it takes a rifle that lies about and ends the game.
        b.loot.clear();
        b.fighters[1].yaw = 3.14;
        assert!(b.sees(0, 1, 90.0) && b.sees(1, 0, 90.0));
        (b.fighters[0].smokes, b.fighters[0].stuns) = (1, 1);
        b.act(&[StepInput { dy: 90, repeat: super::super::Repeat(8), ..Default::default() }, StepInput::hold(&["6"], 1), StepInput::wait(110)]).unwrap();
        assert_eq!((b.clouds.len(), b.player().smokes), (1, 0));
        assert!(!b.sees(1, 0, 90.0), "smoke at its feet hides it");
        b.clouds.clear();
        // It walked about meanwhile.
        let back = |b: &mut Battle| (b.fighters[1].x, b.fighters[1].z, b.fighters[1].yaw) = (80.0, 74.0, 3.14);
        back(&mut b);
        assert!(b.sees(1, 0, 90.0));
        b.act(&[StepInput { dy: -48, repeat: super::super::Repeat(8), ..Default::default() }, StepInput::hold(&["8"], 1), StepInput::wait(88)]).unwrap();
        back(&mut b);
        b.act(&[StepInput::wait(24)]).unwrap();
        assert!(b.fighters[1].blind > 20 && !b.sees(1, 0, 90.0), "blind for {}", b.fighters[1].blind);
    }

    #[test]
    fn thrown_things_burst_by_the_published_rules() {
        // From the hand five seconds; a stun grenade 0.7 s after it touched the ground.
        let bursts = |kind: LootKind, pitch: f32| {
            let mut b = field(75.0);
            b.config.real = true;
            let mut g = b.leaves_the_hand(0, kind, 0.0, pitch, 1.0);
            let (mut steps, mut touched) = (0, 0);
            while g.left > 0 {
                b.flight(&mut g);
                steps += 1;
                if !g.touched { touched = steps; }
            }
            (steps, touched + 1, g.at)
        };
        assert_eq!(bursts(LootKind::Grenade, 0.3).0, 150);
        let (steps, touched, _) = bursts(LootKind::Stun, 0.3);
        assert_eq!(steps, touched + STUN_AFTER_TOUCH);
        let b = { let mut b = field(75.0); b.config.real = true; b };
        let (_, _, at) = bursts(LootKind::Stun, 0.0);
        assert!((b.flies_to(0, LootKind::Stun, 0.0, 0.0)[2] - at[2]).abs() < 0.1, "what is reckoned is what happens");
        // As in the training place: looking up by 29 degrees about 45 m after 3.0 to 3.3 s, and ten to fifteen more in a run.
        let (_, touched, at) = bursts(LootKind::Grenade, 0.5);
        assert!((43.0..47.0).contains(&(at[2] - 60.0)) && (89..=100).contains(&touched), "{at:?} after {touched}");
        let mut b = field(75.0);
        b.config.real = true;
        (b.step, b.fighters[0].trail) = (TRAIL as u64, std::array::from_fn(|k| (80.0, k as f32 * 0.21)));
        let more = b.flies_to(0, LootKind::Grenade, 0.0, 0.5)[2] - at[2];
        assert!((9.0..16.0).contains(&more), "{more}");
        // Deadly to three and a half metres, felt to ten.
        assert!(blast_at(3.4) > 100.0 && blast_at(4.0) < 125.0 && blast_at(9.9) > 0.0 && blast_at(10.1) == 0.0);
        assert!((1..100).all(|k| blast_at(k as f32 / 10.0) <= blast_at((k - 1) as f32 / 10.0)));
        // A vest and lying down take their part.
        let harm = |vest: bool, stance: usize| {
            let mut b = field(75.0);
            b.config.real = true;
            (b.fighters[0].vest, b.fighters[0].vest_left, b.fighters[0].stance) = (vest, real::VEST, stance);
            let at = b.fighters[0].chest();
            b.burst(Flying { kind: LootKind::Grenade, at: [at[0] + 6.0, at[1] - 0.3, at[2]], speed: [0.0; 3], left: 0, by: 1, touched: true, flown: 0 });
            let note = b.under_fire.last().unwrap();
            assert_eq!((note.what, note.who), ("blast", 1));
            100.0 - b.fighters[0].health
        };
        assert!((harm(true, 0) / harm(false, 0) - 0.6).abs() < 0.01 && (harm(false, 2) / harm(false, 0) - 0.8).abs() < 0.01);
    }

    #[test]
    fn standing_still_is_counted_with_and_without_something_before_it() {
        for (aside, foe, still, covered) in [(0.0, 30.0, 2.0, 2.0), (3.0, 30.0, 2.0, 0.0), (0.0, -30.0, 2.0, 0.0), (0.0, 200.0, 0.0, 0.0)] {
            let mut b = Battle::new(5, BattleConfig { bots: 1, size_m: 500.0, like: false, ..BattleConfig::official_close() });
            b.sets_up(vec![Block { lo: [249.7, 251.0], hi: [250.3, 251.6], y: [-5.0, 60.0], solid: Solid::Trunk }]);
            b.goes_on = true;
            b.stand(0, (250.0 + aside, 250.0), 0);
            b.stand(1, (250.0, 250.0 + foe), 0);
            armed(&mut b.fighters[0]);
            b.fighters[1].armed = false;
            // He stands there hung up in a landing, for ever.
            b.fighters[1].lands = Some(Landing { how: super::super::moves::Lands::Hard, left: 1 << 30, way: 0.0, spread: 0.0, hung: false });
            b.act_unseen(&[StepInput::wait(60), StepInput::hold(&["s"], 30)]).unwrap();
            let t = b.truth();
            assert!((t.still_s - still).abs() < 0.1 && (t.still_covered_s - covered).abs() < 0.1, "{aside} {foe}: {} {}", t.still_s, t.still_covered_s);
            b.fighters[0].armed = false;
            b.act_unseen(&[StepInput::wait(30)]).unwrap();
            assert_eq!(b.truth().still_s, t.still_s, "without a gun it does not count");
        }
    }

    #[test]
    fn bullets_that_hit_or_pass_the_player_are_written_down() {
        use super::super::real::Bullet;
        let shot = |aside: f32| {
            let mut b = field(20.0);
            let (from, to) = (b.fighters[1].eye(), b.fighters[0].chest());
            let d = [to[0] + aside - from[0], to[1] - from[1], to[2] - from[2]];
            let long = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let gun = super::super::real::GUNS[0];
            b.bullets.push(Bullet::leaves(1, from, d.map(|v| v / long), gun));
            for _ in 0..10 { b.fly_bullets(); }
            b.under_fire.iter().map(|n| (n.what, n.who)).collect::<Vec<_>>()
        };
        assert_eq!(shot(0.0), [("hit", 1)]);
        assert_eq!(shot(1.2), [("by", 1)]);
        assert!(shot(4.0).is_empty());
    }

    #[test]
    fn behind_the_shoulder_a_held_button_shoulders_and_a_tap_takes_the_sights() {
        let mut b = field(20.0);
        b.config.real = true;
        armed(&mut b.fighters[0]);
        let right = |n: u32| StepInput { buttons: vec!["1".into()], repeat: super::super::Repeat(n), ..Default::default() };
        b.act(&[right(10)]).unwrap();
        assert!(b.aiming && !b.shouldered, "by the eye the button is the sights");
        b.act(&[StepInput::wait(2), StepInput::hold(&["v"], 1), right(12)]).unwrap();
        assert!(b.third && b.shouldered && !b.aiming && b.camera() != b.player().eye());
        b.act(&[StepInput::wait(2)]).unwrap();
        assert!(!b.shouldered && !b.aiming, "let go after a hold");
        b.act(&[right(3), StepInput::wait(2)]).unwrap();
        assert!(b.aiming && b.camera() == b.player().eye(), "a tap");
        let was = b.player().z;
        b.act(&[StepInput::hold(&["w", "LeftShift"], 30)]).unwrap();
        assert!(b.player().z - was < 5.0, "nobody sprints through the sights: {}", b.player().z - was);
        b.act(&[right(3), StepInput::wait(2)]).unwrap();
        assert!(!b.aiming, "and a tap again");
    }

    #[test]
    fn by_the_new_rules_who_lies_shoots_steadier_than_who_stands_and_who_goes_shoots_worst() {
        // How far rounds stray to the side, and how far the rifle has climbed, over two hundred rounds of one kind.
        let shots = |stance: usize, keys: &[&str]| {
            let mut b = field(60.0);
            (b.config.real, b.config.official_screen, b.config.close, b.third) = (true, true, true, true);
            armed(&mut b.fighters[0]);
            let (mut off, mut n, mut climbs) = (0.0f32, 0, 0.0f32);
            for _ in 0..600 {
                let me = &mut b.fighters[0];
                (me.stance, me.mag, me.yaw, me.pitch) = (stance, 30, 0.0, 0.0);
                (me.x, me.z, me.cooldown) = (80.0, 60.0, 0);
                b.bullets.clear();
                let act = StepInput { keys: keys.iter().map(|k| (*k).into()).collect(), buttons: if keys.contains(&"LeftShift") { vec!["0".into()] } else { vec!["0".into(), "1".into()] }, ..Default::default() };
                let straight = b.to_the_cross().0;
                b.act(&[act]).unwrap();
                climbs = climbs.max(b.fighters[0].pitch);
                if let Some(v) = b.bullets.first().map(|k| k.level) {
                    (off, n) = (off + (v[0].atan2(v[1]) - straight).abs(), n + 1);
                }
            }
            (off / n.max(1) as f32, n, climbs)
        };
        let (stands, crouches, lies, walks, crawls, runs) = (shots(0, &[]), shots(1, &[]), shots(2, &[]), shots(0, &["w"]), shots(2, &["w"]), shots(0, &["w", "LeftShift"]));
        println!("strays: stands {stands:?}, crouches {crouches:?}, lies {lies:?}, walks {walks:?}, crawls {crawls:?}, runs {runs:?}");
        let near = |a: f32, b: f32| (a / b - 1.0).abs() < 0.2;
        assert!(near(crouches.0, 0.5 * stands.0) && near(lies.0, 0.2 * stands.0) && near(walks.0, 2.0 * stands.0));
        // Running it has the rifle at the hip as well.
        assert!(near(runs.0, 10.0 * stands.0) && crawls.1 == 0);
        assert!(near(crouches.2, 0.8 * stands.2) && near(lies.2, 0.6 * stands.2));
    }

    #[test]
    fn behind_the_shoulder_a_round_goes_to_the_cross() {
        for far in [6.0f32, 15.0, 40.0] {
            let mut b = field(far);
            armed(&mut b.fighters[0]);
            (b.third, b.config.real) = (true, true);
            // The cross on his chest, as the picture shows it.
            let (cam, at) = (b.camera(), b.fighters[1].chest());
            let to = |cam: [f32; 3]| ((at[0] - cam[0]).atan2(at[2] - cam[2]), ((at[1] - cam[1]) / (at[0] - cam[0]).hypot(at[2] - cam[2])).atan());
            let _ = cam;
            for _ in 0..8 {
                let (yaw, pitch) = to(b.camera());
                (b.fighters[0].yaw, b.fighters[0].pitch) = (yaw, pitch);
            }
            let eye = b.fighters[0].eye();
            let (yaw, pitch) = b.to_the_cross();
            assert!(hits(eye, heading(yaw, pitch), &b.fighters[1]).is_some(), "{far} m");
        }
    }

    #[test]
    fn who_lies_on_a_slope_is_met_along_it_and_not_through_the_wall_behind_him() {
        let mut f = Fighter::at(0.0, 0.0, 0.0);
        (f.stance, f.stretched) = (2, true);
        // From his side, at his shins, so high over his feet's ground.
        let shins = |f: &Fighter, up: f32| hits([-8.0, f.y + up, -1.2], [1.0, 0.0, 0.0], f).is_some();
        assert!(shins(&f, 0.1) && !shins(&f, -0.26));
        f.rise = [0.0, 0.3];
        assert!(shins(&f, -0.26) && !shins(&f, 0.1), "uphill his legs lie lower");
        (f.rise, f.room) = ([0.0; 2], 0.6);
        assert!(!shins(&f, 0.1), "his legs are drawn in");
    }

    #[test]
    fn leaves_over_a_slope_stop_nobody() {
        let mut b = field(60.0);
        let (x, z) = (b.fighters[0].x, b.fighters[0].z);
        let crown = Block { lo: [x + 1.0, z - 3.0], hi: [x + 7.0, z + 3.0], y: [b.fighters[0].y + 1.2, b.fighters[0].y + 5.0], solid: Solid::Leaves };
        let mut blocks = b.blocks.as_ref().clone();
        blocks.push(crown);
        let n = blocks.len() as u32 - 1;
        b.blocks = Arc::new(blocks);
        let mut grid = b.grid.as_ref().clone();
        let cell = b.cell_of(x + 2.0, z).unwrap();
        grid[cell].push(n);
        b.grid = Arc::new(grid);
        assert!(!b.is_free_at(x + 2.0, z, b.fighters[0].y), "by the old rules the whole box does");
        b.config.close = true;
        assert!(b.is_free_at(x + 2.0, z, b.fighters[0].y));
    }

    #[test]
    fn a_thing_behind_its_own_back_is_not_said_to_be_in_the_picture() {
        let mut b = field(60.0);
        (b.config.official_screen, b.config.real) = (true, true);
        let me = b.fighters[0].clone();
        b.loot.clear();
        // One right before its feet and one well to the side.
        for (right, ahead) in [(-0.1, 0.8), (2.5, 4.0)] {
            b.loot.push(Loot { kind: LootKind::Rifle, x: me.x + right, y: me.y, z: me.z + ahead, taken: false, gun: 0 });
        }
        b.fighters[0].yaw = 0.0;
        b.fighters[0].pitch = -0.3;
        b.third = true;
        let things = |b: &Battle| super::super::senses::in_picture(b).into_iter().filter(|s| s.0 == super::super::senses::SightKind::Thing).count();
        assert!(b.camera() != b.player().eye());
        assert_eq!(things(&b), 1);
    }

    #[test]
    fn one_turn_brings_the_cross_onto_somebody_seen_from_behind_the_shoulder() {
        for (far, side, pitch) in [(6.0f32, 4.0f32, 0.0f32), (12.0, -6.0, 0.1), (25.0, 10.0, -0.1), (40.0, -15.0, 0.0)] {
            let mut b = field(far);
            armed(&mut b.fighters[0]);
            (b.third, b.config.real) = (true, true);
            b.fighters[1].x += side;
            b.fighters[0].pitch = pitch;
            let p = super::super::senses::people_shown(&b)[0];
            let (right, up) = super::super::senses::turn_to_pixel(p.x, p.y, pitch);
            let (right, up) = super::super::tactics::round_the_shoulder(right, up, pitch, p.metres);
            b.fighters[0].yaw += right;
            b.fighters[0].pitch += up;
            let eye = b.fighters[0].eye();
            let (yaw, pitch) = b.to_the_cross();
            assert!(hits(eye, heading(yaw, pitch), &b.fighters[1]).is_some(), "{far} m, {side} m aside");
        }
    }

    #[test]
    fn who_fires_from_a_bush_is_given_away() {
        let mut b = small(11, 1);
        b.config.green = true;
        let grown = super::super::green::Green::grow(11, &b.land, &b.blocks, &b.grid, b.cells);
        b.green = Some(Arc::new(grown));
        let hidden = b.green.clone().unwrap().near(80.0, 80.0, 80.0).into_iter().find_map(|p| {
            let y = b.land.height(p.x, p.z);
            (b.fighters[0].x, b.fighters[0].y, b.fighters[0].z, b.fighters[0].stance, b.fighters[0].swims) = (p.x, y, p.z, 1, false);
            [(20.0f32, 0.0f32), (-20.0, 0.0), (0.0, 20.0), (0.0, -20.0)].into_iter().find(|(dx, dz)| {
                let (x, z) = (p.x + dx, p.z + dz);
                let f = &mut b.fighters[1];
                (f.x, f.z, f.yaw, f.stance) = (x, z, (-dx).atan2(-dz), 0);
                b.fighters[1].y = b.land.height(x, z);
                let (eye, chest) = (b.fighters[1].eye(), b.fighters[0].chest());
                !b.blocked(eye, chest) && !b.sees(1, 0, 95.0)
            })
        });
        assert!(hidden.is_some());
        b.fighters[0].fired_at = Some(b.step);
        assert!(b.sees(1, 0, 95.0), "after a round");
        b.step += GIVEN_AWAY;
        assert!(!b.sees(1, 0, 95.0), "and hidden again");
    }

    #[test]
    fn how_far_a_grenade_goes() {
        let far: Vec<f32> = [-1.2f32, -0.9, -0.6, -0.3, -0.2, -0.1, 0.0, 0.1, 0.2, 0.3, 0.4]
            .iter()
            .map(|pitch| {
                let mut b = field(75.0);
                (b.fighters[0].pitch, b.fighters[0].grenades) = (*pitch, 1);
                b.act(&[StepInput::hold(&["5"], 1), StepInput::wait(128)]).unwrap();
                let at = b.flying[0].at;
                (at[0] - b.fighters[0].x).hypot(at[2] - b.fighters[0].z)
            })
            .collect();
        assert!(far.windows(2).all(|w| w[1] > w[0] - 0.5), "{far:?}");
        // By these the player reckons how high to throw.
        assert!((far[3] - 12.0).abs() < 1.0 && (far[6] - 23.0).abs() < 1.0, "{far:?}");
    }

    #[test]
    fn who_goes_straight_on_is_led_and_who_changes_sides_is_not_there() {
        let mut b = field(20.0);
        for step in 1..=40u64 {
            b.step = step;
            // To the right, and back from step 36 on.
            b.fighters[1].x += if step < 36 { 0.14 } else { -0.14 };
            let at = (b.fighters[1].x, b.fighters[1].z);
            b.fighters[1].trail[(step % TRAIL as u64) as usize] = at;
            let off = (b.fighters[1].taken_to_be(step, 4, 1.0).0 - at.0).abs();
            if step == 35 {
                assert!(off < 0.01, "straight on: {off}");
            }
            if step == 39 {
                assert!(off > 1.0, "after the turn: {off}");
            }
        }
    }

    #[test]
    fn a_copy_plays_on_as_the_game_does_until_other_dice_are_thrown() {
        let mut one = small(5, 12);
        one.act(&[StepInput::wait(200)]).unwrap();
        let (mut same, mut other) = (one.clone(), one.clone());
        other.other_dice(9);
        for g in [&mut one, &mut same, &mut other] {
            g.act(&[StepInput::wait(200)]).unwrap();
        }
        let places = |g: &Battle| g.fighters.iter().map(|f| (f.x, f.z)).collect::<Vec<_>>();
        assert_eq!(places(&one), places(&same));
        assert_ne!(places(&one), places(&other));
    }

    #[test]
    fn two_thousand_counts_turn_a_quarter() {
        let mut b = field(50.0);
        b.fighters[1].health = 100.0;
        b.act(&[StepInput { dx: 500, repeat: super::super::Repeat(4), ..Default::default() }]).unwrap();
        assert!((b.fighters[0].yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
    }

    #[test]
    fn a_shot_at_the_middle_of_the_screen_hits_and_a_wall_stops_it() {
        let fire = StepInput { buttons: vec!["0".into(), "1".into()], ..Default::default() };
        let mut b = field(20.0);
        armed(&mut b.fighters[0]);
        b.act(&[fire.clone()]).unwrap();
        assert_eq!((b.truth().shots, b.truth().hits), (1, 1));
        let mut b = field(20.0);
        armed(&mut b.fighters[0]);
        Arc::make_mut(&mut b.blocks).push(Block { lo: [78.0, 70.0], hi: [82.0, 70.5], y: [0.0, 4.0], solid: Solid::Wall });
        for x in [79.0, 81.0] {
            let cell = b.cell_of(x, 70.2).unwrap();
            Arc::make_mut(&mut b.grid)[cell].push(0);
        }
        b.act(&[fire]).unwrap();
        assert_eq!((b.truth().shots, b.truth().hits), (1, 0));
    }

    #[test]
    fn walls_stop_feet_and_the_zone_harms_who_stays_out() {
        for seed in 0..4 {
            let mut b = small(seed, 0);
            b.over = false;
            for _ in 0..40 {
                b.over = false;
                let yaw = b.rng.range_f32(-3.0, 3.0);
                b.fighters[0].yaw = yaw;
                b.fighters[0].health = 100.0;
                for _ in 0..60 {
                    b.over = false;
                    b.advance(&StepInput::hold(&["w", "LeftShift"], 1));
                }
                assert!(b.is_free(b.fighters[0].x, b.fighters[0].z), "seed {seed}: inside a wall");
            }
        }
        let mut b = field(10.0);
        b.zone = Zone { x: 10.0, z: 10.0, r: 5.0 };
        let before = b.fighters[0].health;
        b.advance(&StepInput::wait(1));
        assert!(b.fighters[0].health < before);
    }

    #[test]
    fn a_match_ends_and_every_place_is_given_once() {
        let mut b = small(3, 30);
        // The player waits: the match must still come to its end by itself.
        for _ in 0..400 {
            if b.act(&[StepInput::wait(60)]).unwrap().over {
                break;
            }
        }
        assert!(b.over() && !b.player().alive);
        assert_eq!(b.truth().place, b.player().place);
        let mut places: Vec<u32> = b.fighters.iter().filter(|f| !f.alive).map(|f| f.place).collect();
        places.sort_unstable();
        assert!(places.windows(2).all(|w| w[0] < w[1]), "{places:?}");
        assert_eq!(*places.last().unwrap(), 31);
    }

    #[test]
    fn a_rifle_is_picked_up_emptied_and_loaded_again() {
        let mut b = field(70.0);
        b.fighters[1].yaw = 0.0;
        b.loot = vec![Loot { kind: LootKind::Rifle, x: 80.5, y: 1.0, z: 60.0, taken: false, gun: 0 }, Loot { kind: LootKind::Ammo, x: 80.0, y: 1.0, z: 60.6, taken: false, gun: 0 }];
        b.act(&[StepInput::hold(&["f"], 1), StepInput::wait(1), StepInput::hold(&["f"], 1)]).unwrap();
        let me = b.player();
        assert!(me.armed && me.mag == 30 && me.spare == 30);
        let up = StepInput { dy: -128, repeat: super::super::Repeat(8), ..Default::default() };
        let hold = StepInput { buttons: vec!["0".into()], repeat: super::super::Repeat(120), ..Default::default() };
        b.act(&[up, hold]).unwrap();
        assert_eq!(b.player().mag, 0);
        b.act(&[StepInput::hold(&["r"], 1), StepInput::wait(80)]).unwrap();
        assert_eq!((b.player().mag, b.player().spare, b.truth().reloads_when_empty), (30, 0, 1));
    }

    #[test]
    fn loading_is_not_forgetting_and_no_swimmer_begins_it() {
        let mut b = Battle::new(14, BattleConfig { bots: 1, real: true, ..BattleConfig::default() });
        b.lays_bare();
        b.set_down(400.0, 400.0, 0.0);
        b.config.close = true;
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare) = (true, 0, 90);
        (me.swims, me.moving) = (true, true);
        b.reload(0);
        assert_eq!(b.fighters[0].reload_left, 0, "a stroke would break it off, and the next one again");
        (b.fighters[0].swims, b.fighters[0].moving) = (false, false);
        b.act(&[StepInput::hold(&["r"], 1), StepInput::wait(60)]).unwrap();
        assert!(b.fighters[0].reload_left > 0 && b.truth().empty_s < 0.1, "{}", b.truth().empty_s);
        // Three steps of forgetting count.
        b.fighters[0].reload_left = 0;
        b.act(&[StepInput::wait(30)]).unwrap();
        assert!(b.truth().empty_s > 0.8);
    }

    #[test]
    fn leaves_close_no_way_for_feet() {
        for close in [false, true] {
            let b = Battle::new(11, BattleConfig { size_m: 600.0, bots: 1, close, green: true, ..BattleConfig::default() });
            let (mut looks, mut feet) = (0, 0);
            for c in b.blocks.iter().filter(|c| c.solid == Solid::Leaves).take(300) {
                let (o, d) = ([c.lo[0] - 1.2, (c.y[0] + c.y[1]) / 2.0, (c.lo[1] + c.hi[1]) / 2.0], [1.0, 0.0, 0.0]);
                looks += u32::from(b.first_solid(o, d, 1.2 + (c.hi[0] - c.lo[0]) * 0.4) < 1.2 + (c.hi[0] - c.lo[0]) * 0.4);
                feet += u32::from(b.first_for_feet(o, d, 1.2 + (c.hi[0] - c.lo[0]) * 0.4) < 1.2 + (c.hi[0] - c.lo[0]) * 0.4);
            }
            assert!(looks > 50);
            assert!(if close { feet * 4 < looks } else { feet == looks }, "{close}: {feet} of {looks}");
        }
    }
}
