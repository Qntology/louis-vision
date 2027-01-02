//! A player that uses its senses, playing as people were seen to play: first into the houses near by for a rifle, then
//! from house to house into the next zone, holding out inside; it shoots at whom it sees, turns to what it hears,
//! reloads and heals between fights. It knows the world only through the screen's signs, the map and its [`Senses`].

use std::f32::consts::{PI, TAU};
use std::io::Write;
use std::time::Instant;

use serde::Serialize;

use super::player::{read_map, read_place, read_place_by, read_signs, read_zone, turn, Chart, Signs, Whole, GRID};
use super::advice::{Advice, Order, FACTS};
use super::hearing::{held, NoiseKind, Rounds, SoundMap};
use super::island_eyes::{PATCH, SKY_ROWS};
use super::senses::{dead_in_picture, in_picture, kind_of, matched, people_shown, same_sight, same_way, told_noises, told_sights, told_ways, way_by, Look, Senses, Sight, SightKind, SAME_SIDE, SHOTS_M, WAYS};
use super::sound::AUDIO_RATE;
use super::way_in::{ways_in, WayIn};
use super::world::{turn_between, Battle, MAP_NEAR_M};
use super::{Repeat, StepInput, MAX_DY, RAD_PER_COUNT, STEPS_PER_S};
use crate::render::GameFrame;

/// Going behind things and fighting from there.
#[path = "behind.rs"]
pub mod behind;
#[path = "caught.rs"]
mod caught;
#[path = "asks.rs"]
pub mod asks;
#[path = "doubts.rs"]
mod doubts;
/// What it does with a drone.
#[path = "from_above.rs"]
pub mod from_above;
/// The drone that follows him, and what he has of it.
#[path = "by_his_drone.rs"]
pub mod by_his_drone;
#[path = "knows_areas.rs"]
mod knows_areas;
#[path = "with_others.rs"]
pub mod with_others;
#[path = "throws.rs"]
mod throws;
/// Into rooms: alone, as a squad, and with the drone first.
#[path = "rooms_in.rs"]
pub mod rooms_in;
#[path = "rooms_throws.rs"]
mod rooms_throws;
#[path = "rooms_hold.rs"]
pub mod rooms_hold;
#[path = "rooms_together.rs"]
mod rooms_together;
#[path = "rooms_drone.rs"]
pub mod rooms_drone;
#[path = "rooms_stairs.rs"]
mod rooms_stairs;

const RUN_M_PER_S: f32 = 6.2;
/// How late for the next zone one without a rifle may be for a house. The zone needs 48 s to shrink; before this the player ran past
/// thirteen rifles, late from the first second on, and died without one in a quarter of the matches.
const LATE_FOR_A_RIFLE_S: f32 = 60.0;
const WALK_M_PER_S: f32 = 4.3;
/// Of a hundred ways all about so many are open for eight metres and more to who stands outside. Houses are eight to fourteen metres long.
const OPEN_ALL_ABOUT: u32 = 30;
/// Metres a second across country, looks at the map with it; and the part of the time a zone shrinks after which its rim is there for most who stand outside.
const RUNS_ACROSS: f32 = 5.0;
const RIM_PART: f32 = 0.6;
/// So often in a row it goes to a door in the picture, then for so many steps it leaves them.
const DOORS_IN_A_ROW: u32 = 6;
const DOORS_AGAIN: u64 = 15 * STEPS_PER_S as u64;
/// So long it does not believe the map there again, unless it goes through a door.
const OUTSIDE_FOR: u64 = 20 * STEPS_PER_S as u64;
/// The longest run between two looks, in steps.
const RUN_STEPS: u32 = 42;
/// So many looks it waits behind something for whom it heard.
const WAITS: u32 = 10;

/// Something that stands by itself near by and hides who stands behind it from `towards`: a trunk, a rock or the end of a wall, narrower than
/// what is open on both sides of it. Where it is and how far; the nearest to that direction.
fn stands_alone(ways: &[f32], towards: f32, way_at: impl Fn(usize) -> f32) -> Option<(f32, f32)> {
    if ways.len() != WAYS {
        return None;
    }
    let found = (1..WAYS - 1).filter(|&i| (0.4..7.5).contains(&ways[i]) && (way_at(i) - towards).abs() < 0.45).filter_map(|i| {
        let open = |j: usize| ways[j] > ways[i] + 2.5;
        let left = (0..i).rev().find(|&j| open(j))?;
        let right = (i + 1..WAYS).find(|&j| open(j))?;
        // Wide enough to hide behind and not so wide that nothing is seen beside it.
        let wide = (way_at(right) - way_at(left)) * ways[i];
        (0.35..2.6).contains(&wide).then(|| ((way_at(left) + way_at(right)) / 2.0, ways[i]))
    });
    found.min_by(|a, b| (a.0 - towards).abs().total_cmp(&(b.0 - towards).abs()))
}

/// How far aside it looks in a run.
const PEEK: f32 = 1.25;
/// How fast one goes crouched. Such feet are heard at 23 m, running ones at 45 and more.
const SOFT_M_PER_S: f32 = 3.4;

/// How far a throw goes by how high one looks, on flat ground: from the flight of the real rules.
const THROWS: [(f32, f32); 9] = [(6.8, -0.5), (12.5, -0.3), (17.1, -0.2), (22.9, -0.1), (28.9, 0.0), (34.8, 0.1), (39.1, 0.2), (42.4, 0.3), (44.5, 0.4)];

/// How high to look for so many metres, or nothing when the arm does not reach so far.
fn throws_at(metres: f32, real: bool) -> Option<f32> {
    if metres < 5.0 {
        return Some(-0.75);
    }
    if !real {
        return (metres <= 31.0).then(|| ((metres - 23.0) / 37.0).clamp(-0.5, 0.25));
    }
    let at = THROWS.windows(2).find(|w| metres <= w[1].0)?;
    let part = ((metres - at[0].0) / (at[1].0 - at[0].0)).max(0.0);
    Some(at[0].1 + (at[1].1 - at[0].1) * part)
}

/// Diagnosis only: which senses are exchanged for the truth. Shows where a match is lost; never a score.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub people: bool,
    pub things: bool,
    pub ways: bool,
    pub sounds: bool,
}

impl Told {
    /// `people`, `things`, `ways`, `sounds`; none for another word.
    pub fn of<'a>(words: impl IntoIterator<Item = &'a str>) -> Option<Told> {
        let mut told = Told::default();
        for word in words {
            match word {
                "people" => told.people = true,
                "things" => told.things = true,
                "ways" => told.ways = true,
                "sounds" => told.sounds = true,
                _ => return None,
            }
        }
        Some(told)
    }

    pub fn any(self) -> bool {
        self != Told::default()
    }
}

/// The game that does not wait: milliseconds that go by between a picture and the act that answers it. Taken from measuring
/// ([`Spent`]) and not from the clock of the moment, so that a match goes the same way again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pace {
    /// Every decision: the way of the picture here and of the act back, reading the signs, choosing.
    pub always: u32,
    /// Looking at the picture with the learned eyes. Not while the map lies open.
    pub eyes: u32,
    /// Every piece of sound the ears listen to.
    pub ear: u32,
}

impl Pace {
    /// Steps without a key. One at least: between two acts the game always has one.
    pub fn steps(self, looks: bool, pieces: usize) -> u32 {
        self.steps_and(looks, pieces, 0)
    }

    /// `more`: milliseconds of what it does at some looks only.
    pub fn steps_and(self, looks: bool, pieces: usize, more: u32) -> u32 {
        let ms = more + self.always + if looks { self.eyes } else { 0 } + self.ear * pieces as u32;
        (ms * STEPS_PER_S).div_ceil(1000).max(1)
    }
}

/// How dangerous the moment is, by what the player itself sees and hears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Risk {
    #[default]
    Calm,
    /// A shot or steps near by, or hurt a while ago.
    Alert,
    /// Somebody in the picture, or hurt just now.
    Fight,
}

impl Risk {
    /// New pictures a second that are worth their cost.
    pub fn pictures(self) -> u32 {
        [15, 24, 30][self as usize]
    }

    /// Steps by which the newest picture is old at a step, when so many come a second. 24 do not go evenly into 30 steps: four of five steps
    /// have a new one.
    pub fn stale(self, step: u64) -> u32 {
        match self {
            Risk::Calm => (step % 2) as u32,
            Risk::Alert => u32::from(step % 5 == 4),
            Risk::Fight => 0,
        }
    }

    /// The longest run between two looks, in steps.
    fn longest_run(self) -> u32 {
        [RUN_STEPS, 16, 10][self as usize]
    }
}

/// Milliseconds one decision really took: eyes, ears, the rest.
pub type Spent = [f32; 3];

/// Right and asked, for every stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Looks {
    pub signs: (u32, u32),
    pub people: (u32, u32),
    pub things: (u32, u32),
    /// Directions known to be open or closed.
    pub open: (u32, u32),
    pub sounds: (u32, u32),
    /// Everybody who shot near by, not the loudest alone, where several did.
    pub shooters: (u32, u32),
    /// Runs that came at least half as far as they were meant to.
    pub runs: (u32, u32),
}

/// A zone narrower than this moves on so soon that lying still at its rim only means running later.
const SETTLE_ABOVE_M: f32 = 100.0;
const SHELTER_NEAR_M: f32 = 40.0;

/// Turning round once to find the best way out.
#[derive(Clone, Copy, Debug)]
struct Scan {
    left: u32,
    /// In the middle of a room: what matters is where it is open, not where it wants to go.
    for_door: bool,
    /// Its worth, the direction and how far it is open.
    best: Option<(f32, f32, f32)>,
}

#[derive(Clone, Debug)]
pub struct Survivor {
    /// It puts what it hears people walk on beside what its map shows.
    reads_the_ground: bool,
    /// It keeps its rifle at the shoulder, also while it thinks (rooms_in.rs, rooms_hold.rs).
    ready: bool,
    ready_before: bool,
    /// How the head went in the last steps of the act before in which nothing could be heard yet, their sound, and the step they ended with.
    unheard: (Vec<f32>, Vec<i16>),
    unheard_to: u64,
    /// Rounds in its rifle and beside it as last read, and how many looks in a row said so.
    rifle: (u32, u32, u32),
    /// Its last act loaded; and for how many steps that act held the trigger.
    loads: bool,
    /// Where it looked at the last picture, and how many compasses in a row said something else than its own turning.
    faces: Option<f32>,
    /// What the compass said last that it did not believe: how far beside its own heading, and how many times in a row.
    odd: (f32, u32),
    fires: u32,
    pub(super) lies: bool,
    pub(super) pitch: f32,
    pub(super) chart: Chart,
    searched: Vec<(f32, f32)>,
    /// Houses it could not get into. They are not searched: whoever has no rifle comes back to them when nothing else is left.
    not_in: Vec<(f32, f32)>,
    /// Where it was on the map, and the way it ran from there.
    ran: Option<((f32, f32), f32)>,
    last_way: Option<f32>,
    want: Option<f32>,
    scan: Option<Scan>,
    sees_ways: bool,
    /// Turns left to look round a house.
    search: u32,
    /// Of the ways it has seen since it began to turn round in a house it takes for searched: how many are open far, and all.
    round_it: (u32, u32, (f32, f32)),
    /// How often in a row it went to a door or a window in the picture, and when last.
    doors_seen: (u32, u64),
    /// Here it took itself to be in a house and saw that it was not, and when.
    was_outside: Option<((f32, f32), u64)>,
    /// Turns left to lie still before the map is looked at again.
    hold: u32,
    stuck: u32,
    /// The zone does not wait: nothing else is done until it is inside the next one.
    hurry: bool,
    left_side: bool,
    after_thing: u32,
    sounds: SoundMap,
    rounds: Rounds,
    /// Turns of the head made to hear one sound better.
    listens: u32,
    /// How the head went during the last act, step by step, and whether the rifle was fired.
    went: Vec<f32>,
    /// The sound of the last act, and how many sounds were known before it.
    in_ears: (Vec<i16>, usize),
    /// Its own shots or feet were in its ears.
    loud: bool,
    /// Looks spent on a place where somebody was heard.
    watched: u32,
    /// By the map it is in a house, and how often it found the way shut since it came in.
    indoors: bool,
    /// Metres to the middle of the house it wants into, by the last map and what it ran since. None: it is inside, or wants into none.
    house_m: Option<f32>,
    /// It goes down on a knee to shoot and rises to go on: rounds stray half as far.
    pub kneels: bool,
    /// It is down on that knee.
    low: bool,
    /// It fires with the rifle at the shoulder and the view still behind it, not by the eye: `v` costs nothing, and cover before it hides it as before.
    pub shoulders: bool,
    /// What the picture showed before it was turned into what the eye would see, [`from_the_eye`].
    shown: Vec<Sight>,
    /// From behind the shoulder it turns before it shoots far aside and doubts its own cover; in a room it takes things up by the eye. On trial:
    /// neither won anything in 16 matches each (2.15 points with both, 2.46 without, 13 pairs, 2026-12-30).
    pub doubts: bool,
    pub stoops: bool,
    /// On trial: it shoots only at somebody close, heard, or who has just hit it. To shoot only at whom it saw twice in a row won nothing
    /// (-0.03 points a match, 32 matches, 2026-12-30).
    pub quiet: bool,
    /// Bursts from behind the shoulder at somebody in one direction, that direction, and the step of the last one.
    bursts: (u32, f32, u64),
    /// Until this step it looks by the eye, whatever [`Survivor::views`] says; and where somebody was whom it shot at from behind the shoulder.
    by_eye: u64,
    shot_at: Option<(f32, u64)>,
    boxed: u32,
    /// It goes over sills and through panes (the closer look): what its picture shows of windows and shut doors, the window it ran for last with the
    /// place on the map it took it to be at, places where there turned out to be none, and how often it pressed the key for one.
    pub vaults: bool,
    holes: Vec<WayIn>,
    /// Those it has seen before, on the map, and whether they are windows; the house it wants into; and whether it stands where it last read its place.
    openings: Vec<((f32, f32), bool, f32)>,
    wants_into: Option<(f32, f32)>,
    /// It has just gone at a door or a window, and whether it was in a house then.
    tried_way: Option<bool>,
    /// It presses loose rounds into its magazines until then, and then goes on for a while.
    presses_till: Option<u64>,
    /// The house it means to search.
    wants_house: Option<(f32, f32)>,
    /// Its walk round that house.
    round: Round,
    /// Openings it went back to, and how often.
    went_to: Vec<((f32, f32), u32)>,
    /// It went through a door or a window since it was in a house: before that it cannot be outside.
    got_out: bool,
    /// Looks at the map since it was shut in a room and found no door.
    shut_for: u32,
    fresh: bool,
    /// It has gone through a door or a window since it last stood in the open; and it has not read the map yet since it came down from the plane.
    entered: bool,
    came_down: bool,
    /// Where it was shut in at the last look at the map, and how many looks it has been there.
    boxed_at: Option<(f32, f32)>,
    held: u32,
    claims: u32,
    /// The sign says that it stands before a shut door: how far to the right that is, as far as the picture tells.
    at_door: Option<f32>,
    pub opened: u32,
    leapt: Option<((f32, f32), bool)>,
    no_window: Vec<(f32, f32)>,
    pub leaps: u32,
    /// Diagnosis only: told everything else, it still looks for windows itself, so the scenery is drawn where it does and nowhere else.
    told_all: bool,
    /// Metres to the middle of the house it wants to get into, and the looks spent on getting in.
    door: Option<f32>,
    door_tries: u32,
    /// Steps of the match, as the player counts its own.
    pub(super) now: u64,
    pushed_at: u64,
    /// Metres the last act was meant to bring it on, for the count.
    meant: f32,
    pub looks: Looks,
    /// When it last left a place between two who shot.
    left_at: u64,
    /// The last picture was taken from behind the shoulder, as far as it knows; and when it wants that: never, always, behind cover, there and in rooms.
    third: bool,
    pub views: u8,
    /// Rules on trial: inside the next zone it stays where it is instead of running on to a house far away; hurt by somebody it does not see, it first gets out of his line.
    pub settles: bool,
    /// How often that held it back.
    pub settled: u32,
    pub covers: bool,
    covered_at: u64,
    /// Also on trial: it remembers which ways did not let it through where it stands, and does not run the same way again at once.
    pub recalls: bool,
    /// Whether it has grenades, smoke and stun grenades: by these the key `5` goes round.
    holds: [bool; 3],
    /// How dangerous it was at the last look, how often each, and when it was last hurt.
    pub risk: Risk,
    pub risks: [u32; 3],
    hurt_at: Option<u64>,
    /// On trial: shorter runs where it is dangerous, so that it looks more often.
    looks_out: bool,
    /// Points to a unit of tangent in its pictures. The eyes were taught at one width of view and speak of that.
    pub(super) focal: f32,
    /// By the rules of this match a camera on its chest takes the pictures (bodycam_eyes.rs).
    pub(super) chest: bool,
    /// Which ways to heal did nothing: the key of the first aid kit, of the med kit, of the bandage, the wheel; and what was tried at which health.
    no_use: [bool; 4],
    /// What, at which health, and when.
    tried: Option<(usize, f32, u64)>,
    /// All ways did nothing: not before this step again.
    heals_again_at: u64,
    /// On trial: it lies down before it listens for somebody it does not see. Upright and turning it was attacked as often as in a run
    /// (120 matches, 2026-12-29).
    pub ducks: bool,
    /// On trial: in a run it turns its eyes aside now and then with the key for free look, and the body runs on.
    pub peeks: bool,
    /// How far aside the picture that comes was taken, when it last looked so, and on which side.
    pub(super) peeked: Option<f32>,
    peeked_at: u64,
    peeks_left: bool,
    /// How often it looked aside, and how often somebody was there.
    pub peeks_done: (u32, u32),
    /// On trial: with somebody heard near by it goes crouched, so that it is not heard itself; and how often it did.
    pub hushes: bool,
    pub hushed: u32,
    /// On trial: behind a trunk or a rock near by it waits for whom it heard. In the open waiting loses.
    pub waits: bool,
    /// How often it went behind something, and how many looks it waited there.
    pub lay_in_wait: (u32, u32),
    waited: u32,
    /// The run of this act goes on a way it can go on with at the next look; and how far the last run was meant to go.
    on_the_way: bool,
    ran_m: f32,
    /// On trial: pictures come 15 a second, or as many as the danger asks for.
    few_pictures: bool,
    pictures_by_risk: bool,
    shut: Vec<f32>,
    shut_at: (f32, f32),
    failed: Option<f32>,
    /// The picture before the last run, and how far that act turned the head.
    glance: Option<(super::player::Glance, f32)>,
    /// Presses of the map key after which no map was seen.
    pub(super) asked: u32,
    /// When it last read the near map, and the last zone that was truly read off the whole one.
    map_at: u64,
    zone_read: Option<(f32, f32, f32)>,
    /// The direction the last one it saw or heard was in, and when that was.
    threat: Option<(f32, u64)>,
    seen_at: Option<u64>,
    /// What it knew at its last choice in a fight, and what it chose. Only what it sensed itself.
    pub knew: Option<[f32; FACTS]>,
    pub chose: Order,
    /// Says what to do in a fight; without it, or when it is not sure, the rules do.
    pub advice: Option<std::sync::Arc<Advice>>,
    /// Teaching only: the next choice is made for it.
    pub told_to: Option<Order>,
    /// Steps that go by between a picture and the act that answers it: the asynchronous game does not wait, and holds no key meanwhile.
    pub thinks: u32,
    /// Sets `thinks` anew for every decision by what it has to look at and to listen to.
    pub pace: Option<Pace>,
    /// What every decision took, for measuring. Nothing is decided by it.
    pub spent: Vec<Spent>,
    /// Bullets need time to arrive: it aims before one who moves.
    pub leads: bool,
    /// Where the last one it shot at was, and when: how fast he moves across.
    aimed: Option<(f32, u64)>,
    /// It plays by the official benchmark's keys and the published times (`BattleConfig::like`, `real`).
    pub like: bool,
    pub real: bool,
    /// Metres to the nearest house below at the last look from the plane, and the house it comes down at.
    below: Option<f32>,
    pub(super) lands_at: Option<(f32, f32)>,
    pub(super) jumped: bool,
    /// With the closer look: what it knows between two glances at the map on its way down.
    pub(super) descent: super::fall_in::Descent,
    /// Side of the island. One bigger than [`MAP_NEAR_M`] is read in squares: the one in `chart`, those seen before, and the zone off the whole map.
    pub size_m: f32,
    tile: Option<(u32, u32)>,
    charts: std::collections::HashMap<(u32, u32), Chart>,
    far_zone: Option<(f32, f32, f32)>,
    pub(super) zone_was: Option<(f32, f32, f32)>,
    place_was: Option<(f32, f32)>,
    /// When it last read its place on its feet.
    placed_at: Option<u64>,
    /// Metres it has come since the map told that place, and the way of the run it has just begun: a hole seen between two maps is put on the right spot.
    since: (f32, f32),
    runs: Option<f32>,
    clock_was: Option<(u32, bool)>,
    /// Runs left in the same direction before the map is looked at again, and that direction.
    legs: u32,
    towards: f32,
    /// What it has learned of its rifle, and how rested its legs are (arms.rs). It does nothing where the rules know of neither.
    pub own: super::arms::Own,
    /// For the log: in how many pictures somebody's lamp shone at it.
    pub lights_seen: u32,
    /// When its picture was last that of a dark place.
    pub(super) dark_at: u64,
    /// Its guns, parts, sights and lamp (own_kit.rs).
    pub hands: super::own_kit::Hands,
    /// Its body and its bag, where the whole game is played.
    pub(super) body: super::own_body::OwnBody,
    /// Metres to the next zone at the last look at the map, and looks at the wheel without getting on.
    far_to_go: f32,
    stood: u32,
    /// Things it found worth less than what it wears (armour.rs); and that doors can be kicked in here (kicks.rs), and how often it did.
    passed: super::armour::Passed,
    caught: caught::Caught,
    /// Whom the eye was not sure of.
    unsure: doubts::Doubts,
    /// It throws over the cover of somebody; and what it threw.
    throws: bool,
    thrown: throws::Thrown,
    /// Where it is dangerous and where nobody was; and where on the island its own reckoning of steps began.
    pub areas: super::areas::Areas,
    began_at: Option<[f32; 2]>,
    /// The same by the last map alone and when that was; and how often it had run along something without coming as far as it thought.
    by_map: Option<([f32; 2], u64)>,
    pub slid: u32,
    /// The others of its squad, if it has one.
    pub others: Option<Box<with_others::Together>>,
    /// Whom it hears and does not see it asks who he is before it fires (asks.rs).
    pub asks_first: bool,
    /// The voices of others come to it.
    hears_answers: bool,
    pub asks: asks::Asks,
    boots: bool,
    pub kicked: u32,
    /// The things it knows to stand about, and what it does behind them; and the way to the middle of the next zone by the last map.
    pub behind: behind::Behind,
    pub rooms: rooms_in::Rooms,
    middle_way: Option<f32>,
    /// What a drone has shown it, where the rules know of drones.
    above: Option<Box<from_above::Scout>>,
    follower: Option<Box<by_his_drone::Follower>>,
    /// Where his feet stand, told only while his picture is not painted, and only to know whether they have moved at all: two pictures of
    /// nothing are alike, and by those he would take himself to be caught at every step.
    feet: Option<[f32; 2]>,
}

/// Steps a way to heal takes with the longest of them.
const HEALS_STEPS: u32 = 186;

/// Open doorways: how far to the right, and how far off the wall is. It is open farther between two pieces of wall that stand equally far and close together.
fn doorways(ways: &[f32], at: impl Fn(usize) -> f32) -> Vec<(f32, f32)> {
    let mut found = Vec::new();
    let mut i = 1;
    while i + 1 < ways.len() {
        let wall = ways[i - 1];
        if ways[i] < wall + 1.5 {
            i += 1;
            continue;
        }
        let end = (i..ways.len()).find(|k| ways[*k] < wall + 1.2);
        let Some(end) = end else { break };
        let (wide, other) = ((at(end) - at(i - 1)) * wall.min(ways[end]), ways[end]);
        if wide < 3.4 && (wall - other).abs() < 1.6 + 0.2 * wall {
            found.push(((at(i) + at(end - 1)) / 2.0, wall.max(other)));
        }
        i = end + 1;
    }
    found
}

/// How it goes round a house it wants into.
#[derive(Clone, Debug, Default)]
struct Round {
    house: Option<(f32, f32)>,
    /// Before which walls it stood.
    seen: [bool; 4],
    /// Where it was the last time, in metres from the middle of the house, and to which wall it went.
    last: Option<([f32; 2], usize)>,
}

/// Houses stand square to the map. One side after the other round the house.
const SIDES: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]];
/// From the middle of a house: six metres before its wall the whole of it is in the picture. The roof ends 7.4 m from the middle.
const BEFORE_A_WALL_M: f32 = 12.0;
const ROUND_A_CORNER_M: f32 = 9.5;
/// Looks at the map beside a house without getting in.
const GIVES_UP_AFTER: u32 = 16;

/// Nearer than that it aims at a head, where a body has parts.
const HEADS_M: f32 = 16.0;

/// Whether a rule is tried: `BATTLE_TRY=settle,cover`. One program then plays both ways, and the island stays the same.
pub(super) fn on_trial(rule: &str) -> bool {
    std::env::var("BATTLE_TRY").is_ok_and(|names| names.split(',').any(|name| name == rule))
}

impl Default for Survivor {
    fn default() -> Self {
        Survivor {
            reads_the_ground: false,
            ready: false,
            ready_before: false,
            unheard: Default::default(),
            unheard_to: 0,
            chest: false, lights_seen: 0, dark_at: 0, own: Default::default(), hands: Default::default(), body: Default::default(), size_m: 800.0, heals_again_at: 0, rifle: (0, 0, 0), loads: false, faces: None, odd: (0.0, 0), fires: 0, settled: 0, lies: false, pitch: 0.0, chart: Chart::default(), searched: Vec::new(), not_in: Vec::new(), ran: None, last_way: None, want: None, scan: None, sees_ways: false, search: 0, round_it: (0, 0, (0.0, 0.0)), doors_seen: (0, 0), was_outside: None, hold: 0, stuck: 0, hurry: false,
            left_side: false, after_thing: 0, sounds: SoundMap::default(), rounds: Rounds::default(), listens: 0, went: Vec::new(), in_ears: (Vec::new(), 0), loud: false, watched: 0, indoors: false, house_m: None, shoulders: false, kneels: false, low: false, shown: Vec::new(), doubts: on_trial("doubts"), stoops: on_trial("stoops"), quiet: on_trial("quiet"), bursts: (0, 0.0, 0), by_eye: 0, shot_at: None, boxed: 0,
            vaults: false, holes: Vec::new(), openings: Vec::new(), wants_into: None, tried_way: None, presses_till: None, wants_house: None, round: Round::default(), went_to: Vec::new(), got_out: false, shut_for: 0, fresh: false, entered: false, came_down: true, boxed_at: None, held: 0, claims: 0, at_door: None, opened: 0, leapt: None, no_window: Vec::new(), leaps: 0, told_all: false, door: None, door_tries: 0, now: 0, pushed_at: 0, meant: 0.0, looks: Looks::default(), left_at: 0, third: false, views: std::env::var("BATTLE_VIEWS").ok().and_then(|v| v.parse().ok()).unwrap_or(0), settles: !on_trial("no-settle"), covers: on_trial("cover"), covered_at: 0, recalls: on_trial("recall"), holds: [false; 3], risk: Risk::Calm, risks: [0; 3], hurt_at: None, looks_out: on_trial("risk"), peeks: on_trial("peek"), peeked: None, peeked_at: 0, peeks_left: false, peeks_done: (0, 0), hushes: on_trial("hush"), hushed: 0, focal: super::view::focal(), no_use: [false; 4], tried: None, waits: on_trial("wait"), ducks: on_trial("duck"), lay_in_wait: (0, 0), waited: 0, on_the_way: false, ran_m: 0.0, few_pictures: on_trial("fps15"), pictures_by_risk: on_trial("fpsrisk"), shut: Vec::new(), shut_at: (0.0, 0.0), failed: None, glance: None, asked: 0, map_at: 0, zone_read: None, threat: None, seen_at: None, knew: None, chose: Order::default(), advice: None, told_to: None, thinks: 0, pace: None,
            asks_first: false, hears_answers: false, asks: Default::default(), caught: Default::default(), unsure: Default::default(), throws: false, thrown: Default::default(), areas: Default::default(), began_at: None, by_map: None, slid: 0, others: None, placed_at: None, spent: Vec::new(), leads: false, aimed: None, like: false, real: false, below: None, lands_at: None, jumped: false, descent: Default::default(), tile: None, charts: Default::default(), far_zone: None, zone_was: None, place_was: None, since: (0.0, 0.0), runs: None, clock_was: None, legs: 0, towards: 0.0, far_to_go: 0.0, stood: 0, passed: Default::default(), boots: false, kicked: 0, behind: Default::default(), rooms: Default::default(), middle_way: None, above: None, follower: None, feet: None,
        }
    }
}

pub(super) fn press(key: &str, wait: u32) -> Vec<StepInput> {
    vec![StepInput::hold(&[key], 1), StepInput::wait(wait)]
}

fn foe_free(look: &Look) -> bool {
    look.sights.iter().all(|s| s.kind != SightKind::Person)
}

pub(super) fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

impl Survivor {
    /// The player of the app. It takes no advice yet: what was learned in duels won 408 of 576 of them instead of 338, and
    /// lost 5.1 points (off by 1.1) in whole matches, where somebody is always to be heard (96 told matches, 2026-12-28).
    pub fn trained() -> Self {
        Self::default()
    }

    /// The player that knows the rules of this match.
    pub fn of(config: &super::BattleConfig) -> Self {
        let views = std::env::var("BATTLE_VIEWS").ok().and_then(|v| v.parse().ok()).unwrap_or(if config.official_screen { 4 } else { 0 });
        let views = if config.body_camera { 0 } else { views };
        let shoulders = config.official_screen && !on_trial("fires-by-eye");
        let kneels = config.official_screen && on_trial("kneel");
        Survivor { asks_first: config.unmarked && !on_trial("no-asking"), reads_the_ground: config.treads && !on_trial("deaf-to-floors"), body: super::own_body::OwnBody::new(config.whole), above: (config.drones && on_trial("scouts")).then(Default::default), follower: by_his_drone::Follower::by_trial().filter(|_| config.drones), throws: config.throwables && config.official_screen && on_trial("throws-over"), behind: behind::Behind::of(config), rooms: rooms_in::Rooms::of(config), boots: config.kicks_doors && !on_trial("opens-softly"), own: super::arms::Own::of(config), hands: super::own_kit::Hands::of(config), vaults: config.close && !on_trial("no-vault"), views, shoulders, kneels, focal: if config.official_screen { super::view::OFFICIAL_FOCAL } else { super::view::focal() }, third: config.official_screen && !config.body_camera, chest: config.body_camera, like: config.like, real: config.real, size_m: config.size_m, ..Survivor::trained() }
    }

    /// Metres of a cell of the map it finds its way on.
    pub(super) fn cell_m(&self) -> f32 {
        if self.size_m > MAP_NEAR_M { MAP_NEAR_M } else { self.size_m }.max(1.0) / GRID as f32
    }

    /// Where it is, where the next zone is, and the houses around, off the open map. A big island takes two looks: the zone off the whole
    /// map, the houses and its own place off the near one. What it has to do for the second look comes back as an act.
    pub(super) fn read_whole(&mut self, signs: &Signs, frame: &GameFrame, heading: f32) -> Result<Whole, Vec<StepInput>> {
        if self.size_m <= MAP_NEAR_M {
            self.chart.read(frame);
            let whole = read_map(frame, heading).ok_or_else(|| press("m", 1))?;
            self.minds_a_slide(whole.place);
            if self.rooms.places {
                let (at, cell) = (self.behind.stands_at(), self.cell_m());
                (self.place_was, self.since) = (Some(whole.place), (0.0, 0.0));
                self.began_at = Some([whole.place.0 * cell - at[0], whole.place.1 * cell - at[1]]);
            }
            return Ok(whole);
        }
        // A new zone is drawn when the clock starts again.
        let clock = signs.clock.unwrap_or((0, false));
        if self.clock_was.is_some_and(|(s, shrinks)| shrinks && !clock.1 || clock.0 > s + 2 && shrinks == clock.1) {
            self.far_zone = None;
        }
        self.clock_was = Some(clock);
        // As long as the late zones wait: after that the one it knows may be gone. Earlier it only looks again more often than it must.
        if self.now > self.map_at + 45 * STEPS_PER_S as u64 {
            self.far_zone = None;
        }
        let wheel = |way: i32| vec![StepInput { scroll: way, ..StepInput::wait(1) }, StepInput::wait(1)];
        let cell = self.cell_m();
        let Some((a, b)) = signs.tile else {
            let part = self.size_m / GRID as f32 / cell;
            // Not to be read this time: then the one known before, or the middle of the island, and on. It must never stand turning the map.
            let read = self.zone_on(frame).map(|z| (z.0 * part, z.1 * part, z.2 * part));
            self.zone_read = read.or(self.zone_read);
            self.map_at = self.now;
            self.far_zone = read.or(self.zone_was).or(Some((GRID as f32 * part / 2.0, GRID as f32 * part / 2.0, GRID as f32 * part / 4.0)));
            self.zone_was = self.far_zone;
            return Err(wheel(1));
        };
        let Some(zone) = self.far_zone else { return Err(wheel(-1)) };
        let origin = (a as f32 * GRID as f32 / 2.0, b as f32 * GRID as f32 / 2.0);
        if self.tile != Some((a, b)) {
            let kept = self.charts.remove(&(a, b)).unwrap_or_else(|| Chart::at(origin));
            let before = std::mem::replace(&mut self.chart, kept);
            if let Some(tile) = self.tile.replace((a, b)) {
                self.charts.insert(tile, before);
            }
        }
        self.chart.read(frame);
        self.map_at = self.now;
        // Where it cannot see its own mark it goes by the last place it knew.
        // On its feet it cannot have come farther than it can run since the last time it knew.
        let about = self.place_was.zip(self.placed_at).filter(|_| signs.aloft.is_none() && signs.speed.is_none()).map(|(p, when)| (p.0 - origin.0, p.1 - origin.1, ((self.now - when) as f32 / STEPS_PER_S as f32 * 7.0 + 12.0) / cell));
        let seen = read_place_by(frame, heading, about).map(|p| (p.0 + origin.0, p.1 + origin.1));
        let place = seen.or(self.place_was.map(|p| (p.0 + self.since.0 / cell, p.1 + self.since.1 / cell))).ok_or_else(|| wheel(-1))?;
        self.placed_at = if signs.aloft.is_none() && signs.speed.is_none() { if seen.is_some() { Some(self.now) } else { self.placed_at } } else { None };
        if seen.is_some() {
            self.since = (0.0, 0.0);
        }
        self.place_was = Some(place);
        if seen.is_some() {
            self.minds_a_slide(place);
            let (at, cell) = (self.behind.stands_at(), self.cell_m());
            self.began_at = Some([place.0 * cell - at[0], place.1 * cell - at[1]]);
        }
        Ok(Whole { place, next_zone: zone })
    }

    /// If the map has it far beside where its keys have brought it since the last map, it has not come as far as they said: it ran along a wall or a fence and
    /// was held up by it, which changes the picture as a run does and is noticed by nothing else. Ten such runs made eighty metres (seed 981131).
    fn minds_a_slide(&mut self, place: (f32, f32)) {
        /// The map is read as well as this.
        const SLID_M: f32 = 6.0;
        if !self.behind.any() {
            return;
        }
        let cell = self.cell_m();
        let begins = |at: [f32; 2]| [place.0 * cell - at[0], place.1 * cell - at[1]];
        let now = begins(self.behind.stands_at());
        if let Some((was, when)) = self.by_map {
            let by = [now[0] - was[0], now[1] - was[1]];
            if by[0].hypot(by[1]) > SLID_M {
                self.behind.has_slid(by, when);
                self.slid += 1;
            }
        }
        self.by_map = Some((begins(self.behind.stands_at()), self.now));
    }

    /// The next zone on the whole map, in its cells.
    fn zone_on(&self, frame: &GameFrame) -> Option<(f32, f32, f32)> {
        let part = self.size_m / GRID as f32 / self.cell_m();
        read_zone(frame, self.zone_read.map(|z| (z.0 / part, z.1 / part, z.2 / part)))
    }

    /// The key for the map. After three presses without one it turns a little: what stands behind the map is all that can change.
    pub(super) fn ask_map(&mut self) -> Vec<StepInput> {
        self.asked += 1;
        if self.asked % 4 == 0 { turn(0.4, &[]) } else { press("m", 1) }
    }

    /// Out of the plane over houses of the next zone, and down beside one. The map says where that is; it stays open on the way.
    fn drop_in(&mut self, signs: &Signs, frame: &GameFrame, metres_up: u32) -> Vec<StepInput> {
        let heading = signs.heading.unwrap_or(0.0).rem_euclid(TAU);
        if !signs.map_open {
            return press("m", 1);
        }
        let whole = match self.read_whole(signs, frame, heading) {
            Ok(whole) => whole,
            Err(act) => return act,
        };
        let (at, (zx, zy, r)) = (whole.place, whole.next_zone);
        let metres = self.cell_m();
        // Many houses close together are worth a longer way.
        let worth = |h: &(f32, f32)| {
            let beside = self.chart.houses.iter().filter(|o| apart(**o, *h) * metres < 70.0).count().min(6) as f32;
            beside * 60.0 - apart(*h, at) * metres
        };
        let best = |inside: bool| self.chart.houses.iter().filter(|h| !inside || apart(**h, (zx, zy)) < r * 0.85).max_by(|a, b| worth(a).total_cmp(&worth(b))).copied();
        let high = metres_up > super::like::OPENS_AT as u32;
        if self.lands_at.is_none() && high && !self.jumped {
            let house = best(true);
            let to_zone = (apart(at, (zx, zy)) - r * 0.5).max(0.0) * metres;
            let leaves = self.below.is_some_and(|before| to_zone > before + 1.0);
            self.below = Some(to_zone);
            let reach = self.size_m.min(4000.0) * 0.16;
            let near = house.filter(|h| apart(*h, at) * metres < reach);
            if self.now > u64::from(super::like::DOOR_STEPS) && (near.is_some() || leaves) {
                (self.lands_at, self.jumped) = (near, true);
                return press("f", 1);
            }
            return vec![StepInput::wait(8)];
        }
        self.jumped = true;
        let Some(goal) = self.lands_at.or_else(|| best(true)).or_else(|| best(false)).or(Some((zx, zy))) else { return vec![StepInput::wait(8)] };
        // Low down the nearest one is taken, whatever was meant.
        let goal = if metres_up < 60 && apart(goal, at) * metres > 60.0 { best(false).unwrap_or(goal) } else { goal };
        self.lands_at = self.chart.houses.contains(&goal).then_some(goal);
        let (off, far) = super::like::way_to(at, goal, heading);
        let far = far * metres;
        let mut act = turn(off, &[]);
        act.push(if far > 9.0 {
            let speed = if high { super::like::GLIDES } else { super::like::CHUTE_GLIDES };
            StepInput { repeat: Repeat(((far - 8.0) / speed * STEPS_PER_S as f32).clamp(3.0, 30.0) as u32), ..StepInput::hold(&["w"], 1) }
        } else if high {
            StepInput::hold(&["LeftShift"], 20)
        } else {
            StepInput::wait(15)
        });
        act
    }

    /// At the wheel: towards the next zone until it is well inside, or until the car does not get on.
    fn drive_on(&mut self, signs: &Signs, frame: &GameFrame) -> Vec<StepInput> {
        let heading = signs.heading.unwrap_or(0.0).rem_euclid(TAU);
        if !signs.map_open {
            return vec![StepInput::hold(&["m", "w"], 1), StepInput::hold(&["w"], 2)];
        }
        let whole = match self.read_whole(signs, frame, heading) {
            Ok(whole) => whole,
            Err(act) => return act,
        };
        let (at, (zx, zy, r)) = (whole.place, whole.next_zone);
        self.far_to_go = (apart(at, (zx, zy)) - r * 0.5).max(0.0) * self.cell_m();
        self.stood = if signs.speed.is_some_and(|s| s < 8) { self.stood + 1 } else { 0 };
        if self.far_to_go < 15.0 || self.stood > 24 {
            self.far_to_go = 0.0;
            return vec![StepInput::hold(&["Space"], 110), StepInput::hold(&["m"], 1), StepInput::wait(1), StepInput::hold(&["f"], 1), StepInput::wait(3)];
        }
        // Before a wall: back and to the side, then on.
        if self.stood > 0 && self.stood % 6 == 5 {
            self.left_side = !self.left_side;
            return vec![StepInput::hold(&["s", if self.left_side { "a" } else { "d" }], 45), StepInput::hold(&["w", if self.left_side { "d" } else { "a" }], 25)];
        }
        let next = self.chart.ahead(at, (zx, zy));
        let off = turn_between(heading, (next.0 - at.0).atan2(next.1 - at.1));
        let turns = ((off.abs() / 1.3 * (1.0 + signs.speed.unwrap_or(0) as f32 / 43.0) * STEPS_PER_S as f32) as u32).min(12);
        let mut act = Vec::new();
        if turns > 0 {
            act.push(StepInput::hold(&["w", if off > 0.0 { "d" } else { "a" }], turns));
        }
        act.push(StepInput::hold(&["w"], 14 - turns));
        act
    }

    pub fn advised(advice: Option<std::sync::Arc<Advice>>) -> Self {
        Survivor { advice, ..Survivor::default() }
    }

    /// Where a body has parts a vest takes most of what strikes the chest, and two rounds on the head are the end of him. Near by it is large enough to be
    /// aimed at: it is as high as its own eyes, if he stands as it does. How far up that is says how far below its own eyes the place it was told of lies: of one who stands whole before it, of one who crouches,
    /// or of one who is half hidden or on a higher floor, and of him the place is near the head already.
    pub(super) fn up_to_his_head(&self, up: f32, heard_m: Option<f32>) -> f32 {
        let (down, far) = (self.pitch + up, heard_m.unwrap_or(self.own.away()));
        if !self.body.is_on() || self.third || !(1.0..HEADS_M).contains(&far) || on_trial("chest-only") {
            return 0.0;
        }
        let under = far * down.tan();
        let more = if under < -0.7 { 0.27 } else if under < -0.25 { (0.02 - under).clamp(0.3, 0.45) } else { 0.12 };
        ((under + more) / far).atan() - down
    }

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
        if self.low && self.behind.any() {
            self.low = false;
            act.push(StepInput::hold(&["c"], 1));
        }
    }

    fn run(&mut self, act: &mut Vec<StepInput>, turn_by: f32, way: f32, metres: f32) {
        self.behind.leaves();
        self.stand(act);
        act.extend(turn(turn_by, &[]));
        let steps = ((metres / RUN_M_PER_S * STEPS_PER_S as f32) as u32).clamp(4, RUN_STEPS);
        act.push(StepInput { repeat: Repeat(steps), ..StepInput::hold(&["w", "LeftShift"], 1) });
        self.meant = steps as f32 / STEPS_PER_S as f32 * RUN_M_PER_S;
        self.ran_m = self.meant;
        self.last_way = Some(way);
        self.runs = Some(way);
        self.want = (self.legs > 0).then_some(self.towards);
        self.legs = self.legs.saturating_sub(1);
    }

    /// What a way is worth: open, towards where it wants to go, not back where it came from.
    fn worth(&self, way: f32, open: f32, want: f32, pull: f32) -> f32 {
        let back = self.last_way.is_some_and(|last| turn_between(last + PI, way).abs() < 0.6);
        open - pull * turn_between(way, want).abs() - if back { 3.0 } else { 0.0 }
    }

    fn go(&mut self, heading: f32, want: f32, ways: &[f32]) -> Vec<StepInput> {
        self.on_the_way = true;
        let mut act = Vec::new();
        let off = turn_between(heading, want);
        if ways.is_empty() {
            self.run(&mut act, off, want, 9.0);
            return act;
        }
        let closed: Vec<f32> = ways.iter().enumerate().map(|(i, open)| if self.shut.iter().any(|way| turn_between(*way, heading + self.way_at(i)).abs() < 0.35) { open.min(1.0) } else { *open }).collect();
        let ways = closed.as_slice();
        let best = |player: &Self, pull: f32| {
            let all = ways.iter().enumerate().map(|(i, open)| (player.worth(heading + player.way_at(i), *open, want, pull), heading + player.way_at(i), *open));
            all.max_by(|a, b| a.0.total_cmp(&b.0)).expect("there are ways")
        };
        if let Some(through) = self.opens_the_door(heading, want) {
            return through;
        }
        // In a room nobody can walk out of just now: to a shut door in the picture, or where it has to be out soon through a window as well. From above
        // that is the shortest way down.
        if self.vaults && self.indoors && (self.shut_for > 2 || ways.iter().enumerate().all(|(i, open)| *open < 6.0 || turn_between(heading + self.way_at(i), want).abs() > 1.2)) {
            // Three times from corner to corner without a door: then the window, though all the village hears it. One ran so for a minute with two in sight.
            let soon = self.hurry || self.boxed > 1 || self.shut_for > 2 || self.hurt_at.is_some_and(|at| self.now < at + 90);
            if let Some(there) = self.goes_for_a_hole(heading, 0.8, soon) {
                self.scan = None;
                return there;
            }
            // Its picture from behind the shoulder does not show them.
            self.by_eye = self.now + 45;
        }
        if self.vaults && self.indoors && self.scan.is_some_and(|s| s.for_door) {
            // It looks about for the way out: the first open doorway is one. The farthest way was mostly the one from corner to corner.
            self.by_eye = self.now + 60;
            if let Some(out) = self.goes_out(heading, ways) {
                return out;
            }
        }
        if let Some(mut scan) = self.scan.take() {
            let here = best(self, if scan.for_door { 0.3 } else { 1.5 });
            if scan.best.is_none_or(|b| here.0 > b.0) {
                scan.best = Some(here);
            }
            if scan.left > 0 {
                scan.left -= 1;
                self.scan = Some(scan);
                act.extend(turn(1.2, &[]));
                return act;
            }
            let (_, way, open) = scan.best.expect("one look at least");
            self.run(&mut act, turn_between(heading, way), way, open + 0.6);
            return act;
        }
        if off.abs() > 0.45 {
            act.extend(turn(off, &[]));
            return act; // looks before it runs; the want stays
        }
        if let Some(middle) = self.door.take() {
            // Open nearly as far as the middle of the house: that is a door. Else on, round the house.
            // Doors are mostly shut now: what is open beside the corner of a house is no way in. A doorway has wall on both sides of it.
            let is_door = |i: usize| {
                let shut = |k: &usize| ways[*k] < (middle * 0.8).min(9.0);
                let (a, b) = ((0..i).rev().find(shut), (i + 1..WAYS).find(shut));
                a.zip(b).is_some_and(|(a, b)| (self.way_at(b) - self.way_at(a)) * ways[a].min(ways[b]) < 3.6 && (ways[a] - ways[b]).abs() < 3.0)
            };
            let into = ways.iter().enumerate().filter(|(i, _)| !self.vaults || is_door(*i)).map(|(i, open)| (heading + self.way_at(i), *open)).filter(|(way, open)| turn_between(*way, want).abs() < 0.6 && *open >= (middle * 0.8).min(9.0));
            if let Some((way, open)) = into.min_by(|a, b| turn_between(a.0, want).abs().total_cmp(&turn_between(b.0, want).abs())) {
                self.entered = true;
                self.run(&mut act, turn_between(heading, way), way, open.min(middle));
            } else if let Some(through) = self.goes_for_a_hole(heading, 0.7, true) {
                self.door = Some(middle);
                return through;
            } else if let Some(back) = self.vaults.then(|| self.goes_back_to_an_opening(heading)).flatten() {
                self.door = Some(middle);
                return back;
            } else if let Some(on) = self.vaults.then(|| self.goes_round(heading)).flatten() {
                return on;
            } else if self.vaults && !self.fresh {
                // It came up to what looked like a door, and no sign says that it is one: where is it, and what is there to be seen from farther off?
                self.want = None;
                return self.ask_map();
            } else {
                let side = if self.left_side { -1.0 } else { 1.0 };
                // Doors are shut: it goes round so far off that a whole side of the house is in the picture.
                let (round, far) = if self.vaults { (if middle < 10.5 { 2.2 } else if middle < 14.0 { 1.6 } else { 1.2 }, 8.0) } else { (if middle < 8.0 { 1.75 } else { 1.3 }, 5.0) };
                let way = want + side * round;
                self.run(&mut act, turn_between(heading, way), way, far);
            }
            return act;
        }
        let (_, way, open) = best(self, 6.0);
        if open < 3.0 {
            self.boxed += u32::from(self.indoors);
            if self.vaults && self.indoors {
                // So close to a wall it sees neither a door nor a window: from the middle of the room it does.
                self.want = None;
                return self.ask_map();
            }
            self.scan = Some(Scan { left: 5, for_door: false, best: None });
            act.extend(turn(0.0, &[]));
            return act;
        }
        self.run(&mut act, turn_between(heading, way), way, open - 0.3);
        act
    }

    /// By a house or in one, with a picture by the eye.
    fn looks_for_openings(&self) -> bool {
        self.vaults && !self.third && !(self.told_all && self.rooms.places) && (self.indoors || self.house_m.is_some_and(|m| m < 19.0))
    }

    /// Before a shut door on the way it wants: opens it and goes through. It never presses the key where the sign says that the door is open.
    fn opens_the_door(&mut self, heading: f32, want: f32) -> Option<Vec<StepInput>> {
        let right = self.at_door.take().filter(|right| turn_between(heading + right, want).abs() < if self.indoors { 1.9 } else { 1.2 })?;
        self.opened += 1;
        self.entered = true;
        (self.got_out, self.tried_way) = (self.indoors, Some(self.indoors));
        // It looks at the leaf it wants: the key moves that one alone.
        let mut act = turn(right, &[]);
        // Locked, and it has no key: with the boot, or not at all.
        if self.kicks_it(heading + right) || self.body.locked_out && self.boots && self.own.legs > super::kicks::LEGS_KICK {
            self.kicked += 1;
            self.own.legs = (self.own.legs - super::kicks::LEGS_KICK).max(0.0);
            act.extend([StepInput::hold(&["LeftShift", "f"], 1), StepInput::wait(super::kicks::LASTS + 3)]);
        } else {
            act.extend([StepInput::hold(&["f"], 1), StepInput::wait(9)]);
        }
        self.run(&mut act, 0.0, heading + right, 3.2);
        // The door stays its way until the map says that it is through.
        (self.last_way, self.want, self.scan) = (None, None, None);
        Some(act)
    }

    /// It turned round where it takes itself to be in a house, and to many sides nothing stands for eight metres: it stands before the wall. The map knows
    /// it only by some metres. Five houses of five that late matches had crossed off so were never entered, with five to eight things in each and a rifle
    /// or two (977523, 977526, our own island, 2026-12-31). True when it had to change its mind.
    fn is_outside_after_all(&mut self) -> bool {
        let (open, all, at) = std::mem::take(&mut self.round_it);
        if !self.indoors || on_trial("trusts-the-map") || all < 4 * WAYS as u32 || open * 100 < all * OPEN_ALL_ABOUT {
            return false;
        }
        self.searched.pop();
        (self.indoors, self.entered, self.got_out, self.claims, self.boxed) = (false, false, false, 0, 0);
        self.was_outside = Some((at, self.now));
        true
    }

    /// Seconds until the zone has come most of its way to the next one, by the clock on the screen and the published times. None by the old rules.
    fn rim_comes_in(&self, signs: &Signs) -> Option<f32> {
        let (left, shrinks) = signs.clock.filter(|_| self.like && !on_trial("old-hurry"))?;
        let gone = (self.now / u64::from(STEPS_PER_S)) as u32;
        let ends = super::real::ZONES.iter().scan(0, |at, z| { *at += z.0 + z.1; Some((*at, z.1)) });
        let shrink = ends.clone().find(|(end, _)| gone < *end).map_or(0, |z| z.1) as f32;
        Some(if shrinks { left as f32 * RIM_PART } else { left as f32 + shrink * RIM_PART })
    }

    /// Without a rifle and outside: a door or a window in the picture is gone to at once. It saw one five metres off, looked at the map, turned, and went
    /// round the house for half a minute (977526, 977509, our own island, 2026-12-31).
    fn goes_to_a_door_in_sight(&mut self, heading: f32) -> Option<Vec<StepInput>> {
        if self.indoors || !self.vaults || on_trial("past-doors") {
            return None;
        }
        if let Some(right) = self.at_door {
            self.search = 0;
            return self.opens_the_door(heading, heading + right);
        }
        if self.pitch.abs() > 0.03 || self.scan.is_some() {
            return None;
        }
        if self.now > self.doors_seen.1 + DOORS_AGAIN {
            self.doors_seen.0 = 0;
        }
        if self.doors_seen.0 >= DOORS_IN_A_ROW {
            return None;
        }
        let (cell, all) = (self.cell_m(), self.holes.clone());
        let done = |player: &Self, w: &WayIn| player.on_the_map(w, heading).is_some_and(|p| player.searched.iter().any(|s| apart(*s, p) * cell < 9.0));
        let new: Vec<WayIn> = all.iter().filter(|w| !done(self, w)).copied().collect();
        self.holes = new;
        let act = self.goes_for_a_hole(heading, 0.8, true);
        self.holes = all;
        if act.is_some() {
            (self.doors_seen, self.search) = ((self.doors_seen.0 + 1, self.now), 0);
        }
        act
    }

    /// Somebody has just hit it, somebody was heard right behind the door, or the zone does not wait: then with the boot. Else nobody need hear it.
    fn kicks_it(&self, way: f32) -> bool {
        let behind = || [NoiseKind::Shot, NoiseKind::Steps, NoiseKind::Reload].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).any(|b| b.age < 5.0 && b.metres < super::kicks::HEARS_BEHIND_M && turn_between(b.at, way).abs() < 0.8);
        self.boots && self.own.legs > super::kicks::LEGS_KICK && (self.hurry || self.hurt_at.is_some_and(|at| self.now < at + 120) || behind())
    }

    /// Tests only: it stands before a house it wants into, and somebody has just hit it or not.
    #[cfg(test)]
    pub(super) fn wants_in(&mut self, now: u64, hurt: bool) {
        (self.house_m, self.search, self.by_eye, self.third, self.came_down) = (Some(6.0), 6, now + 200, false, false);
        self.hurt_at = hurt.then_some(now);
    }

    fn on_the_map(&self, w: &WayIn, heading: f32) -> Option<(f32, f32)> {
        let (way, cell) = (heading + w.right, self.cell_m());
        self.here().map(|p| (p.0 + way.sin() * w.metres / cell, p.1 + way.cos() * w.metres / cell))
    }

    /// Where it is: what the map told, and what it has run since.
    fn here(&self) -> Option<(f32, f32)> {
        let cell = self.cell_m();
        self.place_was.map(|p| (p.0 + self.since.0 / cell, p.1 + self.since.1 / cell))
    }

    /// To a door or a window of the house it wants into that it saw before and does not see now: before it, by the map.
    fn goes_back_to_an_opening(&mut self, heading: f32) -> Option<Vec<StepInput>> {
        let (at, house, cell) = (self.place_was.filter(|_| self.fresh)?, self.wants_into?, self.cell_m());
        // Straight before it. From the middle of the house on, the place before a door near a corner lay round that corner.
        let away = |o: &((f32, f32), bool, f32)| (o.0.0 - o.2.sin() * 3.2 / cell, o.0.1 - o.2.cos() * 3.2 / cell);
        let of_it = self.openings.iter().filter(|(o, _, _)| apart(*o, house) * cell < 10.5 && self.no_window.iter().all(|n| apart(*n, *o) * cell > 2.0));
        let costs = |o: &((f32, f32), bool, f32)| apart(away(o), at) * cell + if o.1 { 2.5 } else { 0.0 };
        let found = *of_it.min_by(|a, b| costs(a).total_cmp(&costs(b)))?;
        let opening = found.0;
        if self.walks_to(opening) > 2 {
            // Only forgotten: a door that it sees again before it is one all the same.
            self.openings.retain(|o| o.0 != opening);
            return None;
        }
        let before = away(&found);
        let mut act = Vec::new();
        if apart(before, at) * cell < 2.6 {
            // Here it must be: if it is not in the picture now, there was none.
            let off = turn_between(heading, (opening.0 - at.0).atan2(opening.1 - at.1));
            if off.abs() < 0.4 {
                self.openings.retain(|o| o.0 != opening);
                return None;
            }
            self.want = Some(heading + off);
            act.extend(turn(off, &[]));
            return Some(act);
        }
        let next = self.chart.ahead(at, before);
        let way = (next.0 - at.0).atan2(next.1 - at.1);
        self.run(&mut act, turn_between(heading, way), way, (apart(before, at) * cell).min(7.0));
        act.extend(turn(turn_between(way, (opening.0 - before.0).atan2(opening.1 - before.1)), &[]));
        (self.last_way, self.want) = (None, None);
        Some(act)
    }

    /// How often it has gone to this place now. The map is wrong by some metres, so it may never seem to stand before a pattern on a wall that it took for
    /// a door. Two walks are enough: one went to and fro between such a place and the round of the house for 30 s.
    fn walks_to(&mut self, place: (f32, f32)) -> u32 {
        let cell = self.cell_m();
        match self.went_to.iter_mut().find(|w| apart(w.0, place) * cell < 3.0) {
            Some(w) => { w.1 += 1; w.1 }
            None => { self.went_to.push((place, 1)); 1 }
        }
    }

    /// Before one wall of the house after the other, so far off that all of the wall is in the picture, and round the corners. It looked at the wall it
    /// stands before just now, and there is no way in. Close to the walls, in and out again, it saw few of them: 11 of 32 who were told everything
    /// else had no rifle 90 s after they came down (2026-12-30). None: it has been before all four.
    fn goes_round(&mut self, heading: f32) -> Option<Vec<StepInput>> {
        let (at, house, cell) = (self.place_was.filter(|_| self.fresh)?, self.wants_into?, self.cell_m());
        let me = [(at.0 - house.0) * cell, (at.1 - house.1) * cell];
        if self.round.house.is_none_or(|h| apart(h, house) * cell > 4.0) {
            self.round = Round { house: Some(house), ..Round::default() };
        }
        // It has not come away from where it was: that wall is not to be had.
        if let Some((from, to)) = self.round.last.take() {
            if (from[0] - me[0]).hypot(from[1] - me[1]) < 1.5 {
                self.round.seen[to] = true;
            }
        }
        let along = |k: usize| me[0] * SIDES[k][0] + me[1] * SIDES[k][1];
        let beside = |k: usize| (me[0] * SIDES[k][1]).abs() + (me[1] * SIDES[k][0]).abs();
        let mine = (0..4).max_by(|a, b| along(*a).total_cmp(&along(*b)))?;
        if (7.5..16.0).contains(&along(mine)) && beside(mine) < 4.0 {
            self.round.seen[mine] = true;
        }
        let Some(next) = [0, 1, 3, 2].into_iter().map(|k| (mine + k) % 4).find(|k| !self.round.seen[*k]) else {
            // On to the next house.
            (self.round, self.door_tries) = (Round::default(), GIVES_UP_AFTER + 1);
            return None;
        };
        let to = SIDES[next].map(|v| v * BEFORE_A_WALL_M);
        // Round the corner, not through it.
        let goal = if next == mine {
            to
        } else {
            let turn = if (next + 4 - mine) % 4 == 3 { (mine + 3) % 4 } else { (mine + 1) % 4 };
            let corner = [0, 1].map(|i| (SIDES[mine][i] + SIDES[turn][i]) * ROUND_A_CORNER_M);
            if along(turn) > ROUND_A_CORNER_M - 2.5 && next == turn { to } else { corner }
        };
        self.round.last = Some((me, next));
        let (x, z) = (goal[0] - me[0], goal[1] - me[1]);
        let way = x.atan2(z);
        let mut act = Vec::new();
        self.run(&mut act, turn_between(heading, way), way, x.hypot(z).min(10.0));
        let far = x.hypot(z).min(10.0) / x.hypot(z).max(0.1);
        let there = [me[0] + x * far, me[1] + z * far];
        act.extend(turn(turn_between(way, (-there[0]).atan2(-there[1])), &[]));
        (self.last_way, self.want, self.by_eye) = (None, None, self.now + 120);
        Some(act)
    }

    /// Through the nearest open doorway in the picture, out of the room it is in.
    fn goes_out(&mut self, heading: f32, ways: &[f32]) -> Option<Vec<StepInput>> {
        if self.leaves_by_the_rules() {
            return Some(vec![StepInput::wait(1)]);
        }
        let cell = self.cell_m();
        let (right, wall) = doorways(ways, |i| self.way_at(i)).into_iter().filter(|(right, wall)| {
            let Some(p) = self.here() else { return true };
            let way = heading + right;
            let at = (p.0 + way.sin() * wall / cell, p.1 + way.cos() * wall / cell);
            self.went_to.iter().all(|w| w.1 < 3 || apart(w.0, at) * cell > 2.0)
        }).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let way = heading + right;
        if let Some(p) = self.here() {
            let at = (p.0 + way.sin() * wall / cell, p.1 + way.cos() * wall / cell);
            self.walks_to(at);
        }
        let mut act = Vec::new();
        self.run(&mut act, right, way, wall + 2.5);
        (self.got_out, self.tried_way, self.scan, self.last_way, self.want) = (true, Some(true), None, None, None);
        Some(act)
    }

    /// To the nearest shut door in the picture, or to the nearest window and through it, if `windows`. `aside`: how far beside the middle of the picture
    /// it may be. From too far aside it first goes to a place before it. None: there is none, or it was there before and it was none.
    fn goes_for_a_hole(&mut self, heading: f32, aside: f32, windows: bool) -> Option<Vec<StepInput>> {
        let cell = self.cell_m();
        let place = |w: &WayIn| self.on_the_map(w, heading);
        let new = |w: &&WayIn| place(w).is_none_or(|p| self.no_window.iter().all(|n| apart(*n, p) * cell > 2.2));
        // A door costs less than a pane that is heard all over the village.
        let costs = |w: &WayIn| w.metres + if w.window { 2.5 } else { 0.0 };
        let hole = *self.holes.iter().filter(|w| (windows || !w.window) && w.right.abs() < aside && w.metres < 8.0).filter(new).min_by(|a, b| costs(a).total_cmp(&costs(b)))?;
        let mut act = Vec::new();
        if !hole.window {
            // Close before it the sign says whether it is one.
            if hole.metres < 1.6 {
                self.no_window.extend(place(&hole));
                return None;
            }
            if let Some(at) = place(&hole).filter(|_| self.fresh) {
                if self.walks_to(at) > 5 {
                    self.no_window.push(at);
                    return None;
                }
            }
            let (right, metres) = hole.leaf();
            self.run(&mut act, right, heading + right, metres - 1.0);
            (self.last_way, self.want) = (None, Some(heading + right));
            return Some(act);
        }
        let slant = turn_between(hole.square, hole.right);
        if slant.abs() > 0.55 && hole.metres > 1.6 {
            // Two metres before it, and then it looks again.
            let at = [hole.right.sin() * hole.metres - hole.square.sin() * 2.0, hole.right.cos() * hole.metres - hole.square.cos() * 2.0];
            let way = at[0].atan2(at[1]);
            self.run(&mut act, way, heading + way, at[0].hypot(at[1]));
            act.extend(turn(turn_between(way, hole.square), &[]));
            (self.last_way, self.want) = (None, Some(heading + hole.square));
            return Some(act);
        }
        self.leapt = place(&hole).map(|p| (p, self.indoors));
        self.leaps += 1;
        self.entered = true;
        (self.got_out, self.tried_way) = (self.indoors, Some(self.indoors));
        let way = heading + hole.right;
        self.run(&mut act, hole.right, way, hole.metres + 0.4);
        // A step without the key first, or the press is none. Then the vault carries it on; if there is nothing to vault this is half a second.
        act.push(StepInput::hold(&["w", "Space"], 1));
        act.push(StepInput::hold(&["w"], 14));
        // Till he stands on the other side: on the sill nothing tells whether he is through, and he turned about there.
        act.push(StepInput::wait(24));
        (self.last_way, self.want) = (None, None);
        Some(act)
    }

    /// The map lies open: where to now?
    fn plan(&mut self, signs: &Signs, frame: &GameFrame, ways_known: bool) -> Vec<StepInput> {
        let mut act = press("m", 1);
        let heading = signs.heading.unwrap_or(0.0).rem_euclid(TAU);
        let whole = match self.read_whole(signs, frame, heading) {
            Ok(whole) => whole,
            Err(act) => return act,
        };
        self.legs = 0;
        let (at, (zx, zy, r)) = (whole.place, whole.next_zone);
        let mut want = None;
        if apart(self.shut_at, at) > 1.5 {
            self.shut.clear();
            self.shut_at = at;
        }
        self.shut.extend(self.failed.take());
        if let Some((from, way)) = self.ran.take() {
            // Where runs are cut short they need not come so far.
            let least = if self.looks_out { (0.5 * self.ran_m / self.cell_m()).min(0.7) } else { 0.7 };
            if apart(from, at) < least {
                self.stuck += 1;
                self.chart.bump(at.0 + way.sin() * 1.2, at.1 + way.cos() * 1.2);
                // Wider and wider to one side, then to the other.
                if self.stuck % 5 == 0 {
                    self.left_side = !self.left_side;
                }
                let side = if self.left_side { -1.0 } else { 1.0 };
                want = Some(way + side * (0.8 + 0.3 * (self.stuck % 5) as f32));
            } else {
                self.stuck = self.stuck.saturating_sub(1);
            }
        }
        self.middle_way = (apart(at, (zx, zy)) > 0.15 * r).then(|| (zx - at.0).atan2(zy - at.1));
        let metres = self.cell_m();
        self.behind.knows_the_zone([(zx - at.0) * metres, (zy - at.1) * metres], r * metres);
        let in_zone = |p: (f32, f32), part: f32| apart(p, (zx, zy)) < (r * part).max(0.6);
        let ready = signs.mag.is_some() && signs.spare >= 60;
        // While the zone stands still there may be time for a house outside the next one.
        let seconds = signs.clock.map_or(0.0, |(s, shrinks)| if shrinks { 0.0 } else { s as f32 });
        let grace = if signs.mag.is_none() { LATE_FOR_A_RIFLE_S } else { 0.0 };
        // Who has no rifle yet reckons until the rim is really there: it takes minutes to come, and a run is faster than four metres a second. One turned
        // away from a door seven metres before it, for a zone that was 380 s off (977509, our own island, 2026-12-31).
        let (seconds, grace, pace) = match self.rim_comes_in(signs).filter(|_| signs.mag.is_none()) {
            Some(comes) => (comes, 0.0, RUNS_ACROSS),
            None => (seconds, grace, 4.0),
        };
        let in_time = |h: (f32, f32)| (apart(at, h) + (apart(h, (zx, zy)) - r).max(0.0)) * metres / pace < seconds + grace;
        let to_go = (apart(at, (zx, zy)) - r * 0.9).max(0.0) * metres;
        self.far_to_go = to_go;
        self.hurry = to_go > 0.0 && to_go / pace + 12.0 > seconds;
        // Where shots fall is farther off than the map says.
        let (areas, now) = (on_trial("minds-areas").then(|| self.areas.clone()), self.now);
        let his: Vec<_> = if self.others.is_some() { self.chart.houses.iter().map(|h| (*h, self.is_his_house([h.0 * metres, h.1 * metres]))).collect() } else { Vec::new() };
        let far = |h: &(f32, f32)| apart(*h, at) * metres + his.iter().find(|o| o.0 == *h).map_or(0.0, |o| o.1) + areas.as_ref().map_or(0.0, |a| knows_areas::dreads(a, [at.0 * metres, at.1 * metres], [h.0 * metres, h.1 * metres], now));
        let near = |a: &&(f32, f32), b: &&(f32, f32)| far(a).total_cmp(&far(b));
        let new = |h: &&(f32, f32)| !self.searched.iter().chain(&self.not_in).any(|s| apart(*s, **h) < 1.5);
        let nearest = |new: &dyn Fn(&&(f32, f32)) -> bool, within: f32| self.chart.houses.iter().filter(|h| new(h)).filter(|h| in_zone(**h, 0.85) || in_time(**h)).filter(|h| apart(**h, at) < within).min_by(near).copied();
        let mut house = if ready || (self.hurry && grace == 0.0) { None } else { nearest(&new, 60.0) };
        if let Some(meant) = self.wants_house.filter(|h| self.vaults && house.is_some() && new(&h) && self.chart.houses.contains(h) && apart(*h, at) * self.cell_m() < 26.0) {
            // On its way round a house another one is nearer now and then: it went to and fro between three for a minute and got into none.
            house = Some(meant);
        }
        let mut again = false;
        if house.is_none() && self.vaults && signs.mag.is_none() && !self.hurry {
            // Without a rifle it does not wait beside a wall till the zone comes: a house farther off, and then those it could not get into.
            // One stood so for 230 s and died at 936 s without ever having had one (seen in the looks of its own match, 2026-12-30).
            house = nearest(&new, f32::INFINITY).filter(|h| in_time(*h));
            again = house.is_none() && !self.not_in.is_empty();
            if again {
                house = nearest(&|h| self.not_in.iter().any(|s| apart(*s, **h) < 1.5), f32::INFINITY).filter(|h| in_time(*h));
            }
        }
        // Without a rifle a house on the way is worth being late for.
        self.hurry &= house.is_none();
        self.wants_house = house;
        let shelter = || self.chart.houses.iter().filter(|h| in_zone(**h, 0.8)).min_by(near);
        let (goal, to_search) = match house {
            Some(h) => (h, true),
            None if in_zone(at, 0.8) && self.chart.in_house(at) => (at, false),
            // In a wide zone the way to a far house is the danger, not the open ground: 14 of 22 died running inside the next zone (2026-12-28).
            None if self.settles && signs.mag.is_some() && in_zone(at, 0.9) && r * metres > SETTLE_ABOVE_M && !self.chart.in_water(frame, at) => {
                let near = shelter().copied().filter(|h| apart(*h, at) * metres < SHELTER_NEAR_M);
                self.settled += u32::from(near.is_none());
                (near.unwrap_or(at), false)
            }
            None => (shelter().copied().unwrap_or((zx, zy)), false),
        };
        if again {
            self.not_in.clear();
            self.no_window.clear();
            self.went_to.clear();
        }
        if std::env::var_os("BATTLE_ACTS").is_some() {
            eprintln!("[BATTLE GOAL] step {} house {:?} again {again} hurry {} seconds {seconds:.0} to go {to_go:.0} m, clock {:?}, houses on the map {}, searched {}, not got into {}, at {:.0},{:.0}", self.now, house.map(|h| (((h.0 - at.0) * metres) as i32, ((h.1 - at.1) * metres) as i32)), self.hurry, signs.clock, self.chart.houses.len(), self.searched.len(), self.not_in.len(), at.0 * metres, at.1 * metres);
        }
        // By a wall the map does not tell on which side of it: then it is where it was.
        let beside = |d: f32| [(d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d)].iter().any(|(x, y)| self.chart.in_house((at.0 + x, at.1 + y)));
        self.was_outside = self.was_outside.filter(|o| !self.entered && self.now < o.1 + OUTSIDE_FOR && apart(o.0, at) * metres < 4.0);
        let inside = self.chart.in_house(at) && self.was_outside.is_none();
        // Walls have shut doors now: whoever has gone through none stands before the wall, unless the map has him well within it.
        let within = [(0.7, 0.0), (-0.7, 0.0), (0.0, 0.7), (0.0, -0.7)].iter().all(|(x, y)| self.chart.in_house((at.0 + x, at.1 + y)));
        // Nor does anybody leave a room without its door or its window: beside a corner the map had one outside who ran from wall to wall for a minute.
        let shut_in = !self.got_out && self.chart.houses.iter().any(|h| apart(*h, at) * metres < 8.0);
        self.indoors = if self.vaults { inside && (self.indoors || self.entered || within || self.came_down && !self.jumped || self.claims > 2) || self.indoors && (beside(0.8) || shut_in) } else { inside };
        self.got_out &= self.indoors;
        if std::mem::take(&mut self.came_down) && self.jumped && signs.mag.is_none() && self.vaults {
            // A look all round with its own eye where it came down: often a door or a window of the house beside it is in sight at once. To take itself to be
            // in that house did this good and one harm: the house was never searched.
            if let Some(home) = self.chart.houses.iter().min_by(near).copied().filter(|h| apart(*h, at) * metres < 19.0) {
                (self.house_m, self.wants_into, self.fresh, self.by_eye) = (Some(apart(home, at) * metres), Some(home), true, self.now + 60);
            }
            self.search = 6;
            return act;
        }
        self.entered &= beside(1.2);
        // The map may say so again and again: then it is right.
        self.claims = if inside && !self.indoors { self.claims + 1 } else { 0 };
        if let Some((window, _)) = self.leapt.take_if(|l| l.1 == self.indoors) {
            // It is on the side of the wall where it was.
            self.no_window.push(window);
        }
        self.leapt = None;
        self.house_m = (!self.indoors && self.chart.in_house(goal)).then(|| apart(goal, at) * metres);
        (self.wants_into, self.fresh) = (self.house_m.map(|_| goal), true);
        self.door_tries = if to_search && apart(goal, at) < 6.0 { self.door_tries + 1 } else { 0 };
        let there = to_search && ((self.indoors && apart(goal, at) < 2.4) || self.door_tries > GIVES_UP_AFTER) || !to_search && apart(goal, at) < 1.6 || (!to_search && !self.chart.in_house(goal) && in_zone(at, 0.35));
        if there && want.is_none() {
            self.door_tries = 0;
            if to_search {
                if self.indoors || !self.vaults { self.searched.push(goal) } else { self.not_in.push(goal) }
                (self.search, self.round_it) = (6, (0, 0, at));
            } else {
                self.hold = 6;
            }
            return act;
        }
        self.boxed *= u32::from(self.indoors);
        self.shut_for = if self.indoors { self.shut_for + u32::from(self.boxed > 0) } else { 0 };
        if self.shut_for % 8 == 7 {
            // What it took for no window may have been one after all: the map tells the two sides of a wall apart only by some metres.
            self.no_window.clear();
        }
        if self.boxed > 0 && ways_known {
            // Shut doors and windows show in a picture by the eye.
            self.by_eye = if self.vaults { self.now + 90 } else { self.by_eye };
            // Shut in: from corner to corner it does not find the door. From the middle of the room only the door is open far.
            if let Some(middle) = self.chart.houses.iter().min_by(near).copied() {
                self.ran = None;
                self.last_way = None;
                let far = apart(middle, at) * metres;
                let to = (middle.0 - at.0).atan2(middle.1 - at.1);
                // Still where it was at the last look at the map: something holds it, as the edge of a stair does. Out to another side every time.
                let held = self.boxed_at.replace(at).is_some_and(|was| apart(was, at) < 0.35);
                self.held = if held { self.held + 1 } else { 0 };
                if self.vaults && self.held > 1 {
                    let way = to + self.held as f32 * 2.4;
                    self.run(&mut act, turn_between(heading, way), way, 3.0);
                    self.last_way = None;
                    return act;
                }
                if far > 1.6 && self.boxed < 4 {
                    self.boxed += 1;
                    self.run(&mut act, turn_between(heading, to), to, far);
                    self.last_way = None;
                } else {
                    self.boxed = 1;
                    self.want = Some((goal.0 - at.0).atan2(goal.1 - at.1));
                    self.scan = Some(Scan { left: 6, for_door: true, best: None });
                    act.extend(turn(0.0, &[]));
                }
                return act;
            }
        }
        let aside = want.is_some();
        if on_trial("minds-areas") {
            // Round where somebody is, rather than through it.
            let corner = self.chart.corner();
            self.chart.dread = self.areas.over([corner.0 * metres, corner.1 * metres], metres, GRID, self.now);
        }
        let next = self.chart.ahead(at, goal);
        let want = want.unwrap_or_else(|| (next.0 - at.0).atan2(next.1 - at.1));
        self.ran = Some((at, want));
        self.want = Some(want);
        self.scan = None;
        // Close to a house it wants into: round it until a door shows.
        self.door = (to_search && !(if self.vaults { self.indoors } else { self.chart.in_house(at) }) && apart(goal, at) * metres < if self.vaults { 17.0 } else { 14.0 }).then(|| apart(goal, at) * metres);
        if self.door.is_some() && !(self.recalls && aside) {
            self.want = Some((goal.0 - at.0).atan2(goal.1 - at.1));
        }
        let want = self.want.unwrap_or(want);
        // Across a big island the map is not needed at every step.
        (self.legs, self.towards) = (if self.size_m > MAP_NEAR_M && self.door.is_none() && self.stuck == 0 { ((apart(goal, at) * metres / 20.0) as u32).min(5) } else { 0 }, want);
        if ways_known {
            act.extend(turn(turn_between(heading, want), &[]));
        } else {
            act.extend(self.go(heading, want, &[]));
        }
        act
    }

    /// In a fight: what it senses and remembers, in numbers, and the direction of the other. Nothing here comes from the island itself.
    fn facts(&mut self, signs: &Signs, look: &Look, foe: Option<Sight>, yaw: f32) -> Option<([f32; FACTS], f32)> {
        let heard = [NoiseKind::Shot, NoiseKind::Steps, NoiseKind::Reload].map(|k| self.sounds.belief(k, self.now).filter(|b| b.metres < 90.0 && b.age < 5.0));
        if let Some(foe) = foe {
            (self.threat, self.seen_at) = (Some((yaw + foe.right, self.now)), Some(self.now));
        } else if let Some(b) = heard.iter().flatten().filter(|b| b.sure > 0.5 && b.age < 0.6).min_by(|a, b| a.age.total_cmp(&b.age)) {
            self.threat = Some((b.at, self.now));
        }
        let (threat, since) = self.threat.filter(|(_, at)| self.now < at + 240)?;
        let ago = |at: u64| ((self.now - at) as f32 / STEPS_PER_S as f32 / 8.0).min(1.0);
        let off = turn_between(yaw, threat);
        let mut v = vec![
            signs.health / 100.0, signs.mag.unwrap_or(0) as f32 / 30.0, f32::from(signs.spare > 0), f32::from(signs.hurt), f32::from(foe.is_some()), foe.map_or(0.0, |f| f.right),
            foe.map_or(0.0, |f| f.up * 4.0), off.sin(), off.cos(), ago(since), self.seen_at.map_or(1.0, ago), f32::from(self.lies), self.pitch, (self.rounds.fired as f32 / 30.0).min(1.5),
            f32::from(self.rounds.is_empty(self.now)), f32::from(signs.medkits > 0),
        ];
        for b in heard {
            v.extend(b.map_or([0.0; 6], |b| [1.0, b.age / 5.0, b.sure, b.metres / 60.0, turn_between(yaw, b.at).sin(), turn_between(yaw, b.at).cos()]));
        }
        for part in 0..4 {
            let some = look.ways.iter().skip(part * WAYS / 4).take(WAYS / 4);
            v.push(if look.ways.is_empty() { 0.5 } else { some.sum::<f32>() / (WAYS / 4) as f32 / 10.0 });
        }
        v.push(self.chose as usize as f32 / Order::ALL.len() as f32);
        Some((v.try_into().expect("as many facts as are written down"), threat))
    }

    /// `off`: how far to the right the other is. None: the rules go on, also where an order makes no sense.
    fn obey(&mut self, order: Order, signs: &Signs, foe: Option<Sight>, off: f32) -> Option<Vec<StepInput>> {
        let mut act = Vec::new();
        let side = match order {
            Order::Usual => return None,
            Order::Left | Order::StepLeft => -PI / 2.0,
            Order::Right | Order::StepRight => PI / 2.0,
            Order::Back => PI,
            Order::On => 0.0,
            Order::Watch => {
                act = self.aim(off, -self.pitch);
                act.push(StepInput::wait(4));
                return Some(act);
            }
            Order::Frag | Order::Smoke | Order::Stun => {
                let (key, has, metres) = match order {
                    Order::Frag => ("5", signs.grenades, None),
                    Order::Smoke => ("6", signs.smokes, Some(3.0)),
                    _ => ("8", signs.stuns, None),
                };
                let near = [NoiseKind::Shot, NoiseKind::Steps, NoiseKind::Reload].into_iter().filter_map(|k| self.sounds.belief(k, self.now)).filter(|b| b.age < 6.0).map(|b| b.metres).min_by(f32::total_cmp);
                self.holds = [signs.grenades > 0, signs.smokes > 0, signs.stuns > 0];
                let metres = metres.or(near).unwrap_or(20.0);
                // Farther than the arm reaches it would only burst before him.
                let up = throws_at(metres, self.real).filter(|_| has > 0)?;
                return Some(self.throw(key, off, up));
            }
            Order::Down if self.lies => return None,
            Order::Down => {
                self.lies = true;
                return Some(press("z", 1));
            }
        };
        if matches!(order, Order::StepLeft | Order::StepRight) {
            self.stand(&mut act);
            let key = if side < 0.0 { "a" } else { "d" };
            if let Some(foe) = foe.filter(|_| signs.mag.is_some_and(|m| m > 0)) {
                act.extend(self.aim(foe.right, foe.up));
                act.push(StepInput { keys: vec![key.into()], buttons: vec!["0".into(), "1".into()], dy: 4, repeat: Repeat(9), ..Default::default() });
                act.push(StepInput::wait(1));
            } else {
                act.extend(self.aim(off, -self.pitch));
                act.push(StepInput { repeat: Repeat(8), ..StepInput::hold(&[key], 1) });
            }
            return Some(act);
        }
        // Loads on the way, and looks to where he was at the end.
        if signs.mag.is_some_and(|m| m < 20) && signs.spare > 0 {
            act.push(StepInput::hold(&["r"], 1));
        }
        let level = self.aim(0.0, -self.pitch);
        act.extend(level);
        self.run(&mut act, off + side, 0.0, 4.5);
        self.last_way = None;
        act.extend(turn(-side, &[]));
        Some(act)
    }

    /// How often `5` is pressed until this kind is in the hand: a kind it does not have is passed over.
    fn presses_for(&self, key: &str) -> usize {
        let [frag, smoke, _] = self.holds.map(usize::from);
        match key { "5" => 1, "6" => frag + 1, _ => frag + smoke + 1 }
    }

    /// Throws what is on `key` in the direction `off`, looking `up` so far, and looks straight on again.
    fn throw(&mut self, key: &str, off: f32, up: f32) -> Vec<StepInput> {
        let mut act = Vec::new();
        self.stand(&mut act);
        act.extend(self.aim(off, up - self.pitch));
        if self.like {
            // Taken into the hand until it is the right one, the pin, and let go.
            let presses = self.presses_for(key);
            for _ in 0..presses {
                act.extend(press("5", 3));
            }
            act.push(StepInput::wait(15));
            act.push(StepInput { buttons: vec!["0".into()], repeat: Repeat(6), ..Default::default() });
            act.push(StepInput::wait(20));
        } else {
            act.extend(press(key, 20));
        }
        act.extend(self.aim(0.0, -self.pitch));
        act
    }

    /// The nearest who was heard a moment ago and is known well enough: where in the world, and how far.
    pub fn heard_near(&self, reach: f32) -> Option<(f32, f32)> {
        let all = [NoiseKind::Steps, NoiseKind::Reload, NoiseKind::Shot].into_iter().filter_map(|k| self.sounds.belief(k, self.now));
        all.filter(|b| b.age < 3.0 && b.sure > 0.6 && b.metres < reach).min_by(|a, b| a.metres.total_cmp(&b.metres)).map(|b| (b.at, b.metres))
    }

    fn way_at(&self, i: usize) -> f32 {
        way_by(i, self.focal)
    }

    /// The picture as it was taught to see it: of a camera on its chest straight again and looking where it aims, by what that camera writes on it. None: it is
    /// that already.
    fn straight(&self, frame: &GameFrame, signs: &Signs) -> Option<GameFrame> {
        if !self.chest || signs.map_open {
            return None;
        }
        // With the box in its hands it is the picture of its drone.
        let flies = super::drone_signs::read_box(frame).is_some();
        super::bodycam_eyes::level_on(frame).map(|level| if flies { super::bodycam_eyes::for_the_eye_in_the_air(frame, &level) } else { super::bodycam_eyes::for_the_eye(frame, &level, self.pitch) })
    }

    /// What the eyes say in a picture of another width of view than they were taught at.
    pub fn as_wide(&self, look: &mut Look) {
        let part = super::view::focal() / self.focal;
        if part != 1.0 {
            look.sights.iter_mut().chain(&mut look.maybe).for_each(|s| (s.right, s.up) = ((s.right.tan() * part).atan(), (s.up.tan() * part).atan()));
        }
    }

    /// Something to heal with, when it is not known what there is. The keys 8, 7 and 9 and the wheel are the organiser's own words (client
    /// 0.1.6, lessons.md); what did nothing is not tried again until all did nothing. Then it goes on for a minute: there is nothing, and who
    /// stands and presses keys is overtaken by the zone.
    fn heals(&mut self, health: f32) -> Option<Vec<StepInput>> {
        if self.now < self.heals_again_at {
            return None;
        }
        let Some(what) = (0..4).find(|w| !self.no_use[*w] && !(*w < 1 && health >= 74.0)) else {
            (self.no_use, self.heals_again_at) = ([false; 4], self.now + 60 * u64::from(STEPS_PER_S));
            return None;
        };
        self.tried = Some((what, health, self.now));
        // In pieces: a match that does not wait cannot be called back from a long act. The mouse goes sideways, as the compass tells what came of it.
        Some(match what {
            3 => vec![StepInput::hold(&["GraveAccent"], super::like::WHEEL_STEPS), StepInput { dx: 60, ..StepInput::hold(&["GraveAccent"], 3) }, StepInput::wait(HEALS_STEPS)],
            key => vec![StepInput::hold(&[["8", "7", "9"][key]], 2), StepInput::wait(HEALS_STEPS)],
        })
    }

    /// Whether the way to heal that was tried last did something, by the first health read after it. A wound meanwhile says nothing of it.
    fn judges_what_it_tried(&mut self, signs: &Signs) {
        if let Some((what, before, _)) = self.tried.filter(|(_, _, at)| signs.health_read && self.now >= at + u64::from(HEALS_STEPS)) {
            self.tried = None;
            if !signs.hurt {
                self.no_use[what] = signs.health < before + 5.0;
            }
        }
    }

    fn risk_of(&mut self, signs: &Signs, look: &Look) -> Risk {
        if signs.hurt {
            self.hurt_at = Some(self.now);
        }
        let hurt = |s: u64| self.hurt_at.is_some_and(|at| self.now.saturating_sub(at) < s * u64::from(STEPS_PER_S));
        let near = |kind: NoiseKind, metres: f32, s: f32| self.sounds.belief(kind, self.now).is_some_and(|b| b.metres < metres && b.age < s);
        if signs.aloft.is_some() {
            Risk::Calm
        } else if hurt(2) || !signs.map_open && !foe_free(look) {
            Risk::Fight
        } else if hurt(8) || near(NoiseKind::Shot, 120.0, 4.0) || near(NoiseKind::Steps, 25.0, 3.0) || near(NoiseKind::Reload, 40.0, 4.0) {
            Risk::Alert
        } else {
            Risk::Calm
        }
    }

    /// Cuts a run short where it is dangerous. Everything else, as a turn, a burst, a pause to listen or a bandage, is left whole.
    fn cuts_a_run(&mut self, act: &mut [StepInput]) {
        let longest = self.risk.longest_run();
        // Away from a grenade, or out of somebody's sight, it runs all of it.
        if !self.on_the_way || act.iter().any(|s| !s.buttons.is_empty() || s.keys.iter().any(|k| k != "w" && k != "LeftShift")) {
            return;
        }
        if let Some(run) = act.last_mut().filter(|s| s.has("w") && s.repeat.0 > longest) {
            self.meant *= longest as f32 / run.repeat.0 as f32;
            run.repeat = Repeat(longest);
            self.ran_m = self.meant;
        }
    }

    /// Whether an act is nothing but a turn and a run on a way it can go on with.
    fn only_runs(&self, act: &[StepInput]) -> bool {
        self.on_the_way && act.last().is_some_and(|s| s.has("w")) && act.iter().all(|s| s.buttons.is_empty() && s.keys.iter().all(|k| k == "w" || k == "LeftShift"))
    }

    /// The end of a long run is seen from the side: the key for free look goes down, the eyes turn and the feet go on. The picture that comes
    /// back shows what is there; between two acts the keys are let go and the eyes are before it again.
    fn peeks_from_a_run(&mut self, signs: &Signs, act: &mut Vec<StepInput>) {
        const TURNS: u32 = 4;
        const STAYS: u32 = 3;
        let long = act.last().map_or(0, |s| s.repeat.0);
        if signs.map_open || signs.mag.is_none() || !self.only_runs(act) || long < 16 || self.now < self.peeked_at + 60 {
            return;
        }
        let run = act.last_mut().expect("it runs");
        run.repeat = Repeat(long - TURNS - STAYS);
        let keys = [run.keys.clone(), vec!["LeftAlt".into()]].concat();
        // As far as the next picture still joins the one before it.
        let side = if self.peeks_left { -1.0 } else { 1.0 };
        let each = (side * PEEK / RAD_PER_COUNT / TURNS as f32).round() as i32;
        act.push(StepInput { keys: keys.clone(), dx: each, repeat: Repeat(TURNS), ..Default::default() });
        act.push(StepInput { keys, repeat: Repeat(STAYS), ..Default::default() });
        self.peeked = Some((each * TURNS as i32) as f32 * RAD_PER_COUNT);
        (self.peeked_at, self.peeks_left, self.peeks_done.0) = (self.now, !self.peeks_left, self.peeks_done.0 + 1);
    }

    /// After a look aside: to whom it saw there, or on as before. The ways of that picture are not those before its feet.
    fn after_a_peek(&mut self, aside: f32, signs: &Signs, look: &Look) -> Option<Vec<StepInput>> {
        if signs.map_open || signs.aloft.is_some() {
            return None;
        }
        self.on_the_way = false;
        self.meant = 0.0;
        if let Some(foe) = look.sights.iter().filter(|s| s.kind == SightKind::Person).min_by(|a, b| a.right.abs().total_cmp(&b.right.abs())) {
            self.peeks_done.1 += 1;
            let (right, up) = (aside + foe.right, foe.up);
            return Some(self.aim(right, up));
        }
        // One stride on, straight ahead, and then it looks before itself again. Hurt it does the same: the picture says nothing of who it was.
        self.meant = 8.0 / STEPS_PER_S as f32 * RUN_M_PER_S;
        Some(vec![StepInput { repeat: Repeat(8), ..StepInput::hold(&["w", "LeftShift"], 1) }])
    }

    /// With somebody near who has not seen it, a run becomes a crouched walk: running feet are heard twice as far.
    fn goes_softly(&mut self, signs: &Signs, act: &mut Vec<StepInput>) {
        let near = |kind: NoiseKind, metres: f32| self.sounds.belief(kind, self.now).is_some_and(|b| b.metres > 12.0 && b.metres < metres && b.age < 6.0);
        if signs.map_open || self.hurry || signs.hurt || self.risk == Risk::Fight || !self.only_runs(act) || !(near(NoiseKind::Steps, 60.0) || near(NoiseKind::Reload, 45.0) || near(NoiseKind::Shot, 60.0)) {
            return;
        }
        let run = act.last_mut().expect("it runs");
        // As far as before takes longer; not longer than a run without a look may be.
        let steps = ((run.repeat.0 as f32 * RUN_M_PER_S / SOFT_M_PER_S) as u32).min(RUN_STEPS);
        self.meant *= steps as f32 * SOFT_M_PER_S / (run.repeat.0 as f32 * RUN_M_PER_S);
        self.ran_m = self.meant;
        *run = StepInput { repeat: Repeat(steps), ..StepInput::hold(&["w"], 1) };
        act.insert(0, StepInput::hold(&["c"], 1));
        act.push(StepInput::hold(&["c"], 1));
        self.hushed += 1;
    }

    pub fn decide(&mut self, frame: &GameFrame, signs: &Signs, look: &Look) -> Vec<StepInput> {
        let raw = look;
        let seen;
        self.own.rests(self.now);
        self.hands.looks(frame, signs);
        self.body.reads(frame, self.now);
        self.own.takes(self.hands.slot());
        let above = self.looks_from_above(frame);
        let higher = self.own.looks_again(frame, signs, look, self.went.last().copied().unwrap_or(0.0), self.pitch, self.third, self.focal);
        self.pitch += if above { 0.0 } else { higher };
        self.own.stands_off(look, self.pitch, self.third);
        let (pitch, taken_third) = (self.pitch, self.third);
        self.shown.clear();
        let without = self.leaves_mates_out(signs, look);
        let look = without.as_ref().unwrap_or(look);
        // Out of the air it sees people far below: the few metres from the camera to its eye do not matter.
        let look = if self.third && !signs.map_open && !(self.vaults && signs.aloft.is_some()) {
            self.shown.extend(&look.sights);
            seen = from_the_eye(look);
            &seen
        } else if self.chest && !signs.map_open && signs.aloft.is_none() && signs.speed.is_none() {
            // As far off as the ear has him, or as the one it knows of there; else some distance in the middle of all.
            let yaw = self.faces.or(signs.heading);
            let far = |right: f32| {
                let way = yaw? + right;
                self.heard_at(way).or_else(|| self.danger().filter(|d| d.2 < 4.0 && turn_between(d.0, way).abs() < 0.25).map(|d| d.1))
            };
            seen = from_his_chest(look, &far);
            &seen
        } else {
            look
        };
        self.learns_of_cover(frame, signs);
        if let Some(act) = self.minds_his_drone(frame, signs) {
            self.tells_the_others(signs, &act);
            return act;
        }
        if let Some(act) = self.minds_the_box(signs, look) {
            // His feet stand still, and the mouse turns the drone and not him.
            self.tells_the_others(signs, &act);
            return act;
        }
        self.sees_marks_from_where_it_is();
        let free = if above { None } else { self.comes_free(frame, signs, look) };
        let stance = if self.lies { 2 } else { usize::from(self.low) };
        self.risk = self.risk_of(signs, look);
        self.risks[self.risk as usize] += 1;
        if let Some(aside) = self.peeked.take() {
            if let Some(act) = self.after_a_peek(aside, signs, look) {
                return act;
            }
        }
        self.learns_of_areas(signs, look);
        let room = self.goes_into_rooms(frame, signs, look);
        if let Some(act) = room.as_ref().filter(|_| self.flies_now()) {
            // The box is in its hands: no key of this act is one of its feet, its rifle or its lamp.
            self.remembers_the_rifle_in(act);
            self.tells_the_others(signs, &[]);
            return room.unwrap_or_default();
        }
        let free = room.or(free);
        if let Some(yaw) = signs.heading.filter(|_| !signs.map_open) {
            self.crosses_with_the_eye(look, yaw);
        }
        let free = free.or_else(|| self.acts_on_what_it_showed(signs, look));
        let free = free.or_else(|| self.throws_over(signs, look));
        let free = free.or_else(|| self.smokes_between(signs));
        let free = free.or_else(|| self.stands_still_to_see(signs, look));
        let mut act = match free {
            Some(act) => act,
            None => self.choose_act(frame, signs, look),
        };
        self.holds_for_a_mate(signs, &mut act);
        self.keeps_apart(signs, look, &mut act);
        if self.looks_out {
            self.cuts_a_run(&mut act);
        }
        if self.hushes {
            self.goes_softly(signs, &mut act);
        }
        if self.peeks {
            self.peeks_from_a_run(signs, &mut act);
        }
        if self.recalls && !signs.map_open && act.iter().any(|s| s.has("LeftShift") && s.repeat.0 >= 12) {
            self.glance = Some((super::player::Glance::at(frame), act.iter().filter(|s| !s.has("LeftAlt")).map(|s| s.dx * s.repeat.0 as i32).sum::<i32>() as f32 * RAD_PER_COUNT));
        }
        let (fires, goes) = (act.iter().any(|s| s.presses("0")), act.iter().any(|s| ["w", "a", "s", "d"].iter().any(|k| s.has(k))));
        self.low &= !self.lies;
        if self.kneels && !self.lies && !signs.map_open && if self.low { goes && !fires } else { fires && !goes } {
            act.insert(0, StepInput::hold(&["c"], 1));
            self.low = !self.low;
        }
        // The rifle climbs less low down, so it is drawn down less.
        if self.shoulders && !self.own.knows() && (self.low || self.lies) {
            act.iter_mut().filter(|s| s.presses("0")).for_each(|s| s.dy = (s.dy as f32 * if self.lies { 0.6 } else { 0.8 }).round() as i32);
        }
        // From which place the next look is taken. The key goes down with the first step and costs nothing.
        let third = signs.aloft.is_none() && signs.speed.is_none() && self.wants_shoulder(look);
        let free = act.first().is_some_and(|s| !s.has("v") && !s.has("m") && !s.has("LeftAlt") && !s.has("LeftControl"));
        // A burst is aimed for the place it is fired from: with the eye it does not step back behind the shoulder in the same breath.
        if third != self.third && !signs.map_open && free && !(fires && third) {
            let mut first = act.remove(0);
            let rest = first.repeat.0 - 1;
            first.repeat = Repeat(1);
            let then = StepInput { repeat: Repeat(rest), ..first.clone() };
            first.keys.push("v".into());
            if rest > 0 {
                act.insert(0, then);
            }
            act.insert(0, first);
            self.third = third;
        }
        self.lights_or_turns(signs, look, &mut act);
        let needs = self.hurry || signs.hurt || self.risk == Risk::Fight || !self.on_the_way;
        self.meant *= self.own.paces(&mut act, needs, self.risk.longest_run() * 5 / 4);
        if let Some(way) = self.runs.take() {
            self.since = (self.since.0 + way.sin() * self.meant, self.since.1 + way.cos() * self.meant);
        }
        self.own.remembers(frame, signs, raw, &act, pitch, taken_third);
        self.house_m = self.house_m.map(|m| (m - self.meant).max(0.0));
        if !signs.map_open {
            loads_as_it_goes(signs, &mut act);
        }
        self.fresh &= !act.iter().any(|s| ["w", "a", "s", "d"].iter().any(|k| s.has(k)));
        self.remembers_the_rifle_in(&act);
        self.passed.goes(self.faces.or(signs.heading).unwrap_or(0.0), &act);
        self.remembers_its_steps(&act, signs, stance);
        self.tells_the_others(signs, &act);
        act
    }

    /// How far off the ear has somebody in this direction, if it heard him just now.
    fn heard_at(&self, at: f32) -> Option<f32> {
        // Whom a drone has seen there it knows better.
        if let Some(metres) = self.is_so_far_off(at) {
            return Some(metres);
        }
        [NoiseKind::Shot, NoiseKind::Steps].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 2.0 && turn_between(b.at, at).abs() < 0.4).map(|b| b.metres).min_by(f32::total_cmp)
    }

    /// Nobody to be seen or heard near by, nothing hurts, and this act needs no hand: time for the better gun.
    fn has_time_for_its_guns(&self, signs: &Signs, look: &Look, act: &[StepInput]) -> bool {
        let quiet = |k| self.sounds.belief(k, self.now).is_none_or(|b| b.age > 4.0 || b.metres > 90.0);
        let busy = act.iter().any(|s| ["1", "2", "r", "f", "5", "7", "GraveAccent"].iter().any(|k| s.has(k)) || s.presses("0"));
        foe_free(look) && !signs.hurt && !busy && !self.loads && !signs.can_pick && quiet(NoiseKind::Shot) && quiet(NoiseKind::Steps)
    }

    /// Another rule for its lamp than its own, to set two beside each other.
    pub fn lights_by(&mut self, by: super::own_kit::LampBy) {
        self.hands.by = by;
    }

    /// It is told how light the place is, as the sides of a picture would say it: for drills in which no picture is drawn.
    pub(super) fn knows_the_light(&mut self, light: f32) {
        self.hands.light = light * 130.0;
    }

    /// The key for the lamp or for less power goes down with the first step of an act and costs nothing.
    fn lights_or_turns(&mut self, signs: &Signs, look: &Look, act: &mut Vec<StepInput>) {
        if signs.mag.is_none() || signs.map_open || signs.aloft.is_some() || signs.speed.is_some() {
            return;
        }
        // At its door it goes on before it is in.
        let room = self.indoors || self.house_m.is_some_and(|m| m < AT_THE_DOOR_M);
        // By the rules for rooms it is off as long as it waits outside, and goes on with the first step in.
        let room = self.rooms.wants_light().unwrap_or(room);
        let sees = look.sights.iter().any(|s| s.kind == SightKind::Person).then(|| self.own.away());
        let yaw = signs.heading.unwrap_or(0.0);
        let heard: Vec<super::own_kit::Heard> = [NoiseKind::Shot, NoiseKind::Steps, NoiseKind::Reload].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 2.5 && b.sure > 0.5 && signs.heading.is_some()).map(|b| (turn_between(yaw, b.at), b.metres)).collect();
        let key = if self.hands.lamp(room, sees, &heard) { Some("t") } else if let Some(key) = self.hands.turns_down(self.indoors) { Some(key) } else if self.has_time_for_its_guns(signs, look, act) { self.hands.rather(self.now) } else { None };
        let (Some(key), Some(first)) = (key, act.first().filter(|s| !["LeftAlt", "LeftControl"].iter().any(|k| s.has(k))).cloned()) else { return };
        let rest = StepInput { repeat: Repeat(first.repeat.0.saturating_sub(1)), ..first.clone() };
        act[0].repeat = Repeat(1);
        act[0].keys.push(key.into());
        if rest.repeat.0 > 0 {
            act.insert(1, rest);
        }
    }

    /// Behind something that stands before it, and in a room, the picture from behind the shoulder shows more, and mostly of people who do not
    /// see the player. In the open and along a wall its own back hides more than it gains, and a fight is seen by the eye.
    fn wants_shoulder(&self, look: &Look) -> bool {
        if !(self.views == 4 && self.shoulders) && look.sights.iter().any(|s| s.kind == SightKind::Person) {
            return false;
        }
        let ahead = look.ways.get(WAYS / 2 - 3..WAYS / 2 + 3).map_or(10.0, |w| w.iter().copied().fold(f32::INFINITY, f32::min));
        match self.views {
            0 => false,
            1 => true,
            2 => ahead < 2.0,
            3 => ahead < 2.0 || self.indoors,
            // Under the sky the wide picture from above the shoulder; through a door the eye, for there the wall pushes the camera into its own
            // back and hides the room; inside from behind the shoulder again, which shows the corners beside it.
            _ if self.now < self.by_eye => false,
            _ => self.house_m.is_none_or(|m| m - self.meant > AT_THE_DOOR_M),
        }
    }

    fn choose_act(&mut self, frame: &GameFrame, signs: &Signs, look: &Look) -> Vec<StepInput> {
        // The open map hides the ways: whether it has eyes for them is known from the looks before.
        self.sees_ways |= !look.ways.is_empty();
        self.judges_what_it_tried(signs);
        self.meant = 0.0;
        self.on_the_way = false;
        if let Some(metres) = signs.aloft {
            return if self.vaults { self.falls_in(signs, frame, look, metres) } else { self.drop_in(signs, frame, metres) };
        }
        if signs.speed.is_some() {
            return self.drive_on(signs, frame);
        }
        if signs.can_drive && self.far_to_go > 350.0 && foe_free(look) && !signs.map_open {
            (self.stood, self.legs) = (0, 0);
            return press("f", 4);
        }
        if signs.map_open {
            self.asked = 0;
            return self.plan(signs, frame, self.sees_ways);
        }
        if self.recalls {
            if let Some((before, turned)) = self.glance.take() {
                if before.differs(&super::player::Glance::at(frame), turned, self.focal) < super::player::SAME_PICTURE {
                    // It ran and sees what it saw: the map is asked now and not after five more such runs.
                    (self.failed, self.legs, self.want) = (self.last_way, 0, None);
                }
            }
        }
        self.holes.clear();
        self.at_door = None;
        if let Some(was_in) = self.tried_way.take_if(|_| !look.ways.is_empty()) {
            // Whoever is through has room before him, and whoever is not has the wall before his face. The map knows it only by some metres: one climbed
            // into a house, was told that he stood beside it, and climbed out again to look for a way in.
            let ahead = look.ways[WAYS / 2 - 3..WAYS / 2 + 3].iter().copied().fold(f32::INFINITY, f32::min);
            if ahead > 2.0 {
                (self.indoors, self.entered, self.got_out, self.boxed, self.shut_for, self.claims) = (!was_in, false, false, 0, 0, 0);
                (self.leapt, self.want) = (None, None);
            }
        }
        if self.vaults && self.indoors && self.got_out && look.ways.iter().filter(|w| **w > 8.5).count() * 10 > WAYS * 9 {
            // It went through a door and now it is open all about: outside, though the map has it by the wall still. Else it went back to the middle
            // of the room to look for the door it had just come out of, for minutes.
            (self.indoors, self.entered, self.got_out, self.boxed, self.shut_for, self.claims) = (false, false, false, 0, 0, 0);
        }
        let told = self.rooms.told_holes(self.told_all && !self.third && (self.indoors || self.house_m.is_some_and(|m| m < 19.0)), signs.heading.unwrap_or(0.0));
        if (self.looks_for_openings() || told.is_some()) && self.pitch.abs() < 0.03 {
            self.holes = told.unwrap_or_else(|| ways_in(&super::lifts::lifted(frame), &look.ways, self.focal));
            if self.fresh {
                let (yaw, cell) = (signs.heading.unwrap_or(0.0), self.cell_m());
                for w in self.holes.clone() {
                    let Some(at) = self.on_the_map(&w, yaw) else { continue };
                    if self.no_window.iter().chain(self.openings.iter().map(|o| &o.0)).all(|o| apart(*o, at) * cell > 2.0) {
                        self.openings.push((at, w.window, yaw + w.square));
                    }
                }
            }
        }
        if self.vaults && signs.door == Some(true) && (self.indoors || self.house_m.is_some_and(|m| m < 19.0)) {
            // Its middle, if the picture shows it whole; else straight on.
            let near = self.holes.iter().filter(|w| !w.window && w.metres < 3.5).min_by(|a, b| a.metres.total_cmp(&b.metres));
            self.at_door = Some(near.map_or(0.0, |w| w.leaf().0));
        }
        let armed = signs.mag.is_some();
        let of = |kind: SightKind| look.sights.iter().filter(move |s| s.kind == kind).copied();
        let foe = of(SightKind::Person).min_by(|a, b| a.right.abs().total_cmp(&b.right.abs()));
        let yaw = signs.heading.unwrap_or(0.0);
        // Closer than some fifteen metres he stands below the horizon by more than a tenth.
        let foe = foe.filter(|f| {
            let heard = || [NoiseKind::Shot, NoiseKind::Steps].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).any(|b| b.age < 4.0 && b.metres < 60.0 && turn_between(b.at, yaw + f.right).abs() < 0.5);
            (self.told_all || !self.is_behind_a_wall_there(yaw + f.right)) && !(self.quiet && armed) || self.hurt_at.is_some_and(|when| self.now < when + 90) || self.pitch + f.up < -0.1 || heard()
        });
        let hears = |player: &Self, kind: NoiseKind, reach: f32, age: f32| {
            let near = |b: &super::hearing::Belief| b.metres < reach && b.age < age;
            player.sounds.belief(kind, player.now).filter(near)
        };
        // A pin close by: away from it at once, whatever else goes on.
        if let Some(pin) = hears(self, NoiseKind::Pin, 16.0, 1.2) {
            self.sounds.forget(NoiseKind::Pin);
            let mut act = Vec::new();
            let away = pin.at + PI;
            self.run(&mut act, turn_between(yaw, away), away, 8.5);
            return act;
        }
        self.knew = None;
        if armed && foe.is_none() && !signs.map_open {
            if let Some(act) = self.asks_who_is_there(signs, look, yaw) {
                return act;
            }
        }
        if armed && !self.hurry {
            if let Some((facts, threat)) = self.facts(signs, look, foe, yaw) {
                let order = self.told_to.take().or_else(|| self.advice.as_ref().map(|a| a.choose(&facts))).unwrap_or(Order::Usual);
                (self.knew, self.chose) = (Some(facts), order);
                if let Some(act) = self.obey(order, signs, foe, turn_between(yaw, threat)) {
                    self.want = None;
                    return act;
                }
            }
        }
        // It shot at somebody from behind the shoulder and the eye does not see him: its own cover stands between them. Out to the side the
        // camera looks past, and there he is before the rifle as well. He may also have fallen: the step costs a quarter of a second.
        if let Some((at, _)) = self.shot_at.take_if(|_| !self.third && !(self.chest && self.behind.is_behind_a_wall().is_some())).filter(|(_, when)| foe.is_none() && self.now < when + 60) {
            self.by_eye = 0;
            let mut act = self.aim(turn_between(yaw, at), 0.0);
            act.push(StepInput::hold(&["d"], 8));
            self.meant = 0.0;
            return act;
        }
        self.behind.free = look.ways.get(WAYS / 2 - 3..WAYS / 2 + 3).map(|w| w.iter().copied().fold(f32::INFINITY, f32::min));
        self.behind.ways = (0..look.ways.len().min(WAYS)).map(|i| (self.way_at(i), look.ways[i])).collect();
        if let Some(act) = self.from_behind(frame, signs, foe, yaw) {
            self.behind.moved = true;
            return act;
        }
        if let Some(key) = foe.filter(|_| armed).and_then(|foe| { let heard = self.heard_at(yaw + foe.right); self.hands.changes(heard, self.now) }) {
            return press(key, 23);
        }
        if let (Some(mag), Some(foe)) = (signs.mag, foe) {
            if mag > 0 {
                self.listens = 0;
                let at = yaw + foe.right;
                let before = self.aimed.replace((at, self.now)).filter(|(was, when)| self.now > *when && self.now < when + 25 && turn_between(*was, at).abs() < 0.35);
                let mut lead = 0.0;
                if let Some((was, when)) = before.filter(|_| self.leads) {
                    // As far as he is by the ear, else as fights usually are. The time it thinks passes as well.
                    let far = [NoiseKind::Shot, NoiseKind::Steps].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 2.0 && turn_between(b.at, at).abs() < 0.4).map(|b| b.metres).min_by(f32::total_cmp).unwrap_or(50.0);
                    let each = turn_between(was, at) / (self.now - when) as f32;
                    lead = (each * (super::fly::flight_s(self.hands.flies(), far) * STEPS_PER_S as f32 + self.thinks as f32 + 4.0)).clamp(-0.12, 0.12);
                }
                // From behind the shoulder the camera goes round the head as it turns. The sights take half a second and lost more fights than they
                // won: 153 of 480 lived with them, 195 without (told drills, 2026-12-29).
                let mut foe = foe;
                if self.third && self.wants_shoulder(look) {
                    if let Some(shown) = look.sights.iter().position(|s| *s == foe).and_then(|i| self.shown.get(i)) {
                        // As far as the ear has him, else twenty metres. Near and far to the side that is wrong by more than he is wide: then it
                        // turns first and shoots at the next look, when he is close to the middle and the distance matters little.
                        let heard = [NoiseKind::Shot, NoiseKind::Steps].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 2.0 && turn_between(b.at, at).abs() < 0.4).map(|b| b.metres + 2.0).min_by(f32::total_cmp);
                        let wide = self.doubts && shown.right.abs() > TURNS_FIRST;
                        (foe.right, foe.up) = super::tactics::round_the_shoulder(shown.right, shown.up, self.pitch, heard.unwrap_or(20.0).max(4.0));
                        if wide {
                            let mut act = self.aim(foe.right, foe.up);
                            act.push(StepInput::wait(1));
                            return act;
                        }
                    }
                    // Two bursts, and he still stands there: does its own cover take them? The eye knows, for there the rounds begin.
                    let same = self.now < self.bursts.2 + 60 && turn_between(self.bursts.1, at).abs() < 0.35;
                    self.bursts = (if same { self.bursts.0 + 1 } else { 1 }, at, self.now);
                    self.fired_that_way(at);
                    if self.doubts && self.bursts.0 >= 2 {
                        (self.bursts.0, self.by_eye, self.shot_at) = (0, self.now + 75, Some((at, self.now)));
                    }
                }
                // As far as the ear has him, else as he stands in the picture: a slow round falls.
                let over = [NoiseKind::Shot, NoiseKind::Steps].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 2.0 && turn_between(b.at, at).abs() < 0.4).map(|b| b.metres).min_by(f32::total_cmp);
                let over = self.hands.holds_over(over.unwrap_or(self.own.away()));
                let near = [NoiseKind::Shot, NoiseKind::Steps].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 2.0 && turn_between(b.at, at).abs() < 0.4).map(|b| b.metres).min_by(f32::total_cmp);
                let mut act = self.aim(foe.right + lead, foe.up + over + self.up_to_his_head(foe.up, near));
                // The rifle climbs: it is drawn down as it fires. The last step lets the sight go, so that the next look is not magnified.
                // Standing: shooting while it steps aside, or stepping aside between bursts, lost more duels than it won (288 told duels, 2026-12-28).
                if self.own.knows() {
                    let far = [NoiseKind::Shot, NoiseKind::Steps].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 2.0 && turn_between(b.at, at).abs() < 0.4).map(|b| b.metres).min_by(f32::total_cmp);
                    let small = self.own.is_small(far);
                    let burst = self.own.burst(signs.single, small, if self.lies { 0.6 } else if self.low { 0.8 } else { 1.0 });
                    let through = self.hands.sights(far.unwrap_or(self.own.away()), signs.single);
                    act.extend(match through { Some(sights) => super::own_kit::through(sights, burst, &["LeftShift".to_string()]), None => burst });
                    return act;
                }
                if signs.single {
                    for _ in 0..3 {
                        act.push(StepInput { buttons: vec!["0".into(), "1".into()], dy: 5, ..Default::default() });
                        act.push(StepInput { buttons: vec!["1".into()], repeat: Repeat(5), ..Default::default() });
                    }
                } else {
                    act.push(StepInput { buttons: vec!["0".into(), "1".into()], dy: 4, repeat: Repeat(9), ..Default::default() });
                }
                act.push(StepInput::wait(1));
                return act;
            }
        }
        if armed && foe.is_none() && !signs.hurt && !self.hurry && !self.indoors {
            if let Some(act) = self.guards_who_flies(yaw) {
                return act;
            }
            if let Some(way) = self.wants_to_his_side() {
                return self.go(yaw.rem_euclid(TAU), way.rem_euclid(TAU), &look.ways);
            }
        }
        if !armed && foe.is_none() && !signs.hurt {
            if let Some(act) = self.goes_to_a_door_in_sight(yaw.rem_euclid(TAU)) {
                return act;
            }
        }
        if let Some(want) = self.want.filter(|_| self.hurry && !signs.hurt) {
            return self.go(yaw.rem_euclid(TAU), want, &look.ways);
        }
        if self.hurry && !signs.hurt {
            return self.ask_map();
        }
        let shot = hears(self, NoiseKind::Shot, SHOTS_M, 2.5);
        if signs.hurt && foe.is_none() && !armed {
            // Nothing to answer with: away from the shot.
            if let Some(shot) = shot {
                let away = shot.at + PI;
                let mut act = Vec::new();
                self.run(&mut act, turn_between(yaw, away), away, 8.0);
                return act;
            }
        }
        if let Some(shot) = shot.filter(|_| self.covers && signs.hurt && armed && foe.is_none() && self.now > self.covered_at + 120) {
            // Whoever hit it has it in his sight: across his line to the side that is open farther, and only then it looks for him.
            let off = turn_between(yaw, shot.at);
            // Of a side that is not in the picture the edge nearest to it says most.
            let open = |side: f32| {
                let to = turn_between(0.0, off + side).clamp(self.way_at(0), self.way_at(WAYS - 1));
                look.ways.iter().enumerate().filter(|(i, _)| (self.way_at(*i) - to).abs() < 0.5).map(|(_, open)| *open).fold(0.0, f32::max)
            };
            let side = if open(PI / 2.0) > open(-PI / 2.0) { PI / 2.0 } else { -PI / 2.0 };
            self.covered_at = self.now;
            let mut act = Vec::new();
            self.run(&mut act, off + side, yaw + off + side, 9.0);
            return act;
        }
        // Beside the house it wants into, the way in is the cover, and a rifle may lie there: from somebody far off it does not run away again and again, away
        // from the door. Closer than some fifteen metres he stands below the horizon by more than a tenth.
        let far_off = |f: &Sight| self.vaults && !signs.hurt && self.house_m.is_some_and(|m| m < 19.0) && self.pitch + f.up > -0.1;
        if let Some(foe) = foe.filter(|f| !armed && self.search == 0 && !far_off(f)) {
            // Out of sight, to the side that is open.
            let side = if foe.right > 0.0 { -1.9 } else { 1.9 };
            let mut act = Vec::new();
            self.run(&mut act, side, yaw + side, 8.0);
            return act;
        }
        if nearly_empty(signs) {
            return press("r", if !self.real { 68 } else if signs.mag == Some(0) { 95 } else { 74 });
        }
        if armed {
            // Who is near enough to matter: a shot at it, somebody loading, steps. Told what sounds, the player of before lost points by it: it
            // turned its head three times by fixed angles and stood looking for three seconds. These rules won 2.5 points (off by 0.9) of 120
            // matches nobody had seen.
            let steps = hears(self, NoiseKind::Steps, 35.0, 2.0);
            let loads = hears(self, NoiseKind::Reload, 25.0, 2.2);
            // Between two who shoot nobody stands still: away from both, to the side that is open.
            if foe.is_none() && self.now > self.left_at + 120 {
                let near: Vec<f32> = self.sounds.beliefs(NoiseKind::Shot, self.now).iter().filter(|b| b.age < 3.0 && b.metres < 90.0 && b.sure > 0.6).map(|b| b.at).collect();
                if near.iter().any(|a| near.iter().any(|b| turn_between(*a, *b).abs() > 0.9)) {
                    let ways = (0..16).map(|i| i as f32 * TAU / 16.0);
                    if let Some(way) = ways.max_by(|a, b| { let far = |w: f32| near.iter().map(|n| turn_between(w, *n).abs()).fold(f32::INFINITY, f32::min); far(*a).total_cmp(&far(*b)) }) {
                        (self.left_at, self.listens, self.watched) = (self.now, 0, 0);
                        let mut act = Vec::new();
                        self.run(&mut act, turn_between(yaw, way), way, 12.0);
                        return act;
                    }
                }
            }
            if let Some(noise) = loads.or(shot.filter(|s| signs.hurt || s.metres < 90.0)).or(steps).filter(|b| b.up.abs() < 0.5 || b.metres > 15.0) {
                let off = turn_between(yaw, noise.at);
                if self.ducks && !self.lies && !signs.hurt && foe.is_none() && !self.hurry && noise.metres > 8.0 {
                    self.lies = true;
                    return press("z", 2);
                }
                if noise.sure < 0.72 && self.listens < 3 {
                    // Front or back? The head goes to one side and holds still, then to the other.
                    let fixed = [0.62, -1.15, 1.8][self.listens as usize];
                    // Straight to where he most likely is: if he is there the eyes have him, if not the ears know that he is behind.
                    let to = if off.abs() > 0.3 { off } else { fixed };
                    self.listens += 1;
                    let mut act = self.aim(to, -self.pitch);
                    act.push(StepInput::wait(14));
                    return act;
                }
                if off.abs() > 0.3 {
                    self.listens = 0;
                    self.want = None;
                    return self.aim(off, -self.pitch);
                }
                // He has nothing in the rifle now: closer, while it lasts.
                let open = look.ways.is_empty() || look.ways[WAYS / 2] > 5.0;
                // Rounds are counted for one: when two shoot, nobody knows whose magazine is empty.
                let alone = self.sounds.beliefs(NoiseKind::Shot, self.now).iter().filter(|b| b.age < 5.0 && b.metres < SHOTS_M).count() < 2;
                if (loads.is_some() || alone && self.rounds.is_empty(self.now)) && noise.metres < 60.0 && open && self.now > self.pushed_at + 90 {
                    self.pushed_at = self.now;
                    let mut act = Vec::new();
                    self.run(&mut act, off, noise.at, 8.0);
                    return act;
                }
                if self.waits && !signs.hurt && noise.metres > 12.0 && signs.mag.is_some_and(|m| m >= 12) {
                    if let Some((way, metres)) = stands_alone(&look.ways, off, |i| self.way_at(i)) {
                        self.want = None;
                        if metres > 1.7 {
                            // Close behind it, with it between them.
                            self.lay_in_wait.0 += 1;
                            self.waited = 0;
                            let mut act = Vec::new();
                            self.run(&mut act, way, yaw + way, metres - 0.9);
                            self.last_way = None;
                            return act;
                        }
                        if self.waited < WAITS {
                            (self.waited, self.lay_in_wait.1) = (self.waited + 1, self.lay_in_wait.1 + 1);
                            return vec![StepInput::wait(12)];
                        }
                    }
                }
                self.waited = 0;
                // It looks there for a while: he may show himself, or shoot again.
                if self.watched < 1 {
                    self.watched += 1;
                    self.want = None;
                    return vec![StepInput::wait(14)];
                }
                // Nobody there. Whoever else was heard is next.
                for kind in [NoiseKind::Shot, NoiseKind::Steps, NoiseKind::Reload] {
                    self.sounds.forget_at(kind, noise.at);
                }
            }
            (self.listens, self.watched) = (0, 0);
        }
        if signs.worse {
            self.passed.stands_before(self.now);
        }
        if !signs.can_pick && !self.hurry {
            if let Some(act) = self.body.looks_into_it(self.now) {
                return act;
            }
        }
        if signs.can_pick && self.after_thing < 40 {
            use super::kit::Want;
            match self.hands.picks() {
                // What goes into the bag has a sign of its own, and lies before what the key would take up besides.
                _ if self.body.wants().is_some() => {
                    if self.body.wants() == Some(true) {
                        self.after_thing += 4;
                        self.body.takes(self.now);
                        return press("f", 1);
                    }
                    self.passed.stands_before(self.now);
                }
                None => {}
                // Nothing it wants: on, and not back to this one for a while. Whatever else lies about it still sees.
                Some((Want::Leave, _)) => self.passed.stands_before(self.now),
                Some((Want::Change, key)) => {
                    self.after_thing += 4;
                    return press(key, 23);
                }
                Some((want @ (Want::Take | Want::Rounds), _)) => {
                    self.after_thing += 4;
                    if !armed || want == Want::Take && matches!(self.hands.found(), Some(super::kit::Find::Gun(_))) {
                        // What was of no use to it before may fit the new gun.
                        self.passed.forgets();
                    }
                    return press("f", 1);
                }
            }
        }
        // The compass cannot be read before every ground. Waiting for it did not change what stood behind it: one player waited 336 s and
        // the zone went on without it (2026-12-28).
        let Some(heading) = signs.heading.map(|h| h.rem_euclid(TAU)) else { return turn(0.25, &[]) };
        if self.pitch.abs() > 0.02 {
            return self.aim(0.0, -self.pitch);
        }
        self.after_thing = self.after_thing.saturating_sub(1);
        // The lower in the picture, the nearer it lies.
        let far = |s: &Sight| (1.5 / (-s.up).max(0.05).tan()).clamp(0.4, 25.0);
        let open = |s: &Sight| look.ways.is_empty() || (0..WAYS).min_by(|a, b| (self.way_at(*a) - s.right).abs().total_cmp(&(self.way_at(*b) - s.right).abs())).is_some_and(|i| look.ways[i] + 0.6 > far(s).min(9.0));
        if let Some(thing) = of(SightKind::Thing).filter(|s| self.after_thing < 25 && open(s) && far(s) < 18.0 && !self.passed.knows(heading + s.right, far(s), self.now)).min_by(|a, b| far(a).total_cmp(&far(b))) {
            // In a room the wall pushes the camera up to the head, and nobody tells how far: what lies there is looked at by the eye before it goes.
            if self.stoops && self.views == 4 && self.shoulders && self.indoors {
                self.by_eye = self.now + 60;
                if self.third {
                    return vec![StepInput::wait(1)];
                }
            }
            self.after_thing += 2;
            self.passed.goes_to(heading + thing.right, far(&thing));
            // Something low stands between, which the ways do not show: round it, wider each time and then on the other side, and after some tries it lets it be.
            match self.passed.in_vain(far(&thing), self.now) {
                0 => {}
                n @ 1..=4 => {
                    let mut act = Vec::new();
                    self.stand(&mut act);
                    act.extend(turn(thing.right, &[]));
                    act.push(StepInput::hold(&[if n % 2 == 1 { "d" } else { "a" }], 8 + 7 * n));
                    act.push(StepInput::hold(&["w"], 14));
                    self.last_way = None;
                    return act;
                }
                _ => {
                    self.passed.gives_up(self.now);
                    return turn(1.2, &[]);
                }
            }
            let mut act = Vec::new();
            self.stand(&mut act);
            act.extend(turn(thing.right, &[]));
            act.push(StepInput::hold(&["w"], ((far(&thing).min(9.0) / WALK_M_PER_S * STEPS_PER_S as f32) as u32 + 1).min(60)));
            self.last_way = None;
            return act;
        }
        if !self.hurry || self.body.is_urgent() {
            if let Some(act) = self.body.sees_to_itself(self.now, armed.then_some(signs.spare)) {
                return act;
            }
        }
        // Nobody is about: the rounds out of the cartons go into the magazines. He stands for it, and somebody who comes or is heard ends it.
        if armed && !self.hurry && self.seen_at.is_none_or(|t| self.now > t + 4 * u64::from(STEPS_PER_S)) && self.presses_till.is_none_or(|t| self.now < t || self.now > t + 40 * u64::from(STEPS_PER_S)) {
            if let Some(m) = super::magazines::read(frame).filter(|m| m.wants_pressing()) {
                if self.presses_till.is_none_or(|t| self.now > t) {
                    self.presses_till = Some(self.now + 14 * u64::from(STEPS_PER_S));
                }
                self.last_way = None;
                return if m.pressing { vec![StepInput::wait(8)] } else { vec![StepInput::hold(&["r"], 1), StepInput::wait(6)] };
            }
        }
        if self.body.is_on() {
            // The key for healing does what is most urgent, and that has been seen to.
        } else if signs.health < 75.0 && signs.health_read && self.like && !signs.medkits_read && !self.hurry {
            if let Some(act) = self.heals(signs.health) {
                return act;
            }
        }
        if signs.health < 75.0 && signs.medkits > 0 && !self.body.is_on() {
            let steps = if self.real { super::real::HEAL_STEPS + 5 } else { 125 };
            // Officially a wheel opens while the key is held; how long it has to be is not said anywhere.
            return if self.like && self.focal == super::view::focal() { vec![StepInput::hold(&["GraveAccent"], super::like::WHEEL_STEPS + 3), StepInput::wait(steps)] } else { vec![StepInput::hold(&["7"], 1), StepInput::wait(steps)] };
        }
        if self.search > 0 {
            self.search -= 1;
            self.round_it.0 += look.ways.iter().filter(|w| **w > 8.5).count() as u32;
            self.round_it.1 += look.ways.len() as u32;
            if self.search == 0 && self.vaults && self.is_outside_after_all() {
                return self.ask_map();
            }
            if let Some(right) = self.at_door.filter(|_| !self.indoors && !armed) {
                // The sign of a shut door, while it only looks about: in.
                self.search = 0;
                if let Some(through) = self.opens_the_door(heading, heading + right) {
                    return through;
                }
            }
            return turn(1.1, &[]);
        }
        if let Some(want) = self.want {
            return self.go(heading, want, &look.ways);
        }
        if self.hold > 0 {
            if let Some(act) = self.waits_behind(frame, signs, heading) {
                return act;
            }
            self.hold -= 1;
            if !self.lies {
                self.lies = true;
                return press("z", 2);
            }
            let mut act = turn(1.0, &[]);
            act.push(StepInput::wait(20));
            return act;
        }
        self.ask_map()
    }

    /// One look, one answer, of a player that is not on our island: a picture, the sound since the last picture it answered (left and right in
    /// turn) and how many steps have gone by since then. `step` counts from the beginning of the match. Nothing else reaches it.
    /// Steps that went by before its last act began to play were steps without a key, and it held its head still.
    pub fn answer(&mut self, senses: &mut dyn Senses, frame: &GameFrame, audio: &[i16], step: u64, gone: usize) -> Vec<StepInput> {
        let begun = Instant::now();
        let mut signs = read_signs(frame);
        let straight = self.straight(frame, &signs);
        let frame = straight.as_ref().unwrap_or(frame);
        self.keeps_its_rifle(&mut signs);
        let read = begun.elapsed().as_secs_f32() * 1000.0;
        let looks = Instant::now();
        // What its drone shows is not what lies before itself ([`rooms_in::Rooms::eye_above`]).
        let above = self.looks_from_above(frame);
        self.rooms.eye_above = (above && !signs.map_open).then(|| senses.look_from_above(frame));
        let mut look = if signs.map_open || above { Look::default() } else { senses.look_at_picture(frame) };
        self.as_wide(&mut look);
        let eyes = looks.elapsed().as_secs_f32() * 1000.0;
        let (idle, cut) = (gone.saturating_sub(self.went.len()), gone < self.went.len());
        self.went.splice(0..0, std::iter::repeat_n(0.0, idle));
        let whole = self.went.last().copied().unwrap_or(0.0);
        self.went.truncate(gone);
        // The end of an act is where it looks aside. Of an act cut short that was not all done.
        let missing = whole - self.went.last().copied().unwrap_or(0.0);
        self.peeked = self.peeked.map(|aside| if missing.abs() >= aside.abs() { 0.0 } else { aside - missing });
        if cut {
            self.was_cut_short(gone as u32, missing, self.peeked.unwrap_or(0.0));
            self.caught.forgets();
        }
        self.keeps_its_heading(&mut signs);
        let listens = Instant::now();
        self.listen(None, senses, audio, step, 0, signs.heading);
        let ears = listens.elapsed().as_secs_f32() * 1000.0;
        if on_trial("no-doubts") || above { look.maybe.clear() } else { self.asks_ears_and_steps(frame, &signs, &mut look) }
        self.sees_who_shines(frame, signs.map_open || above, &mut look);
        let chooses = Instant::now();
        let act = self.decide(frame, &signs, &look);
        self.keeps_still_picture(frame, &signs, &act);
        self.spent.push([eyes, ears, read + chooses.elapsed().as_secs_f32() * 1000.0]);
        self.went = if self.flies_now() { vec![0.0; act.iter().map(|s| s.repeat.0 as usize).sum()] } else { heads(&act) };
        self.loud = act.iter().any(|s| s.presses("0") || ["w", "a", "s", "d"].iter().any(|k| s.has(k)));
        act
    }

    /// One look, one answer. `told` replaces senses by the truth; `trace` writes what was sensed next to what was there.
    /// Which of its newer rules did something in this match, for the log.
    pub fn rules_used(&self) -> String {
        let (settled, soft, (aside, met)) = (self.settled, self.hushed, self.peeks_done);
        let said = [(settled, format!("[BATTLE SETTLES] stayed {settled} times in a wide zone")), (soft, format!("[BATTLE HUSH] {soft} runs became soft steps")), (aside, format!("[BATTLE PEEKS] {aside} looks aside, somebody there {met} times"))];
        said.into_iter().filter(|(times, _)| *times > 0).map(|(_, line)| line).collect::<Vec<_>>().join("\n")
    }

    /// What an act does to the rifle, for the time its number cannot be read. Ten rounds a second, three steps for one.
    fn remembers_the_rifle_in(&mut self, act: &[StepInput]) {
        // It takes two seconds and more; an act that is shorter leaves the rifle as it was.
        self.loads = act.iter().skip_while(|s| !s.has("r")).map(|s| s.repeat.0).sum::<u32>() >= 66;
        self.fires = act.iter().filter(|s| s.presses("0")).map(|s| s.repeat.0).sum();
    }

    /// It knows how far it turned: before bright clouds the compass cannot be read, one time in four, and a figure read wrong is a turn to nowhere.
    /// A compass that says the same other thing three times in a row is right; three figures that differ from each other are three misread ones.
    fn keeps_its_heading(&mut self, signs: &mut Signs) {
        if signs.aloft.is_some() || signs.speed.is_some() {
            self.faces = signs.heading;
            return;
        }
        // The compass is that of the body: a look aside turns only the eyes.
        let turned = self.went.last().copied().unwrap_or(0.0) - self.peeked.unwrap_or(0.0);
        let own = self.faces.map(|h| h + turned);
        let beside = signs.heading.zip(own).map(|(read, own)| turn_between(own, read)).filter(|b| b.abs() > 0.06);
        self.odd = beside.map_or((0.0, 0), |b| (b, if self.odd.1 > 0 && turn_between(self.odd.0, b).abs() < 0.06 { self.odd.1 + 1 } else { 1 }));
        signs.heading = match (signs.heading, own) {
            (Some(read), Some(_)) if self.odd.1 == 0 || self.odd.1 > 2 => {
                self.odd = (0.0, 0);
                Some(read)
            }
            (read, own) => own.map(|h| h.rem_euclid(TAU)).or(read),
        };
        self.faces = signs.heading;
    }

    /// A number that cannot be read is no missing rifle: nobody loses his here. What was read twice in a row stays until something else is read;
    /// one reading alone may be a pattern on the ground.
    fn keeps_its_rifle(&mut self, signs: &mut Signs) {
        match signs.mag {
            Some(mag) => self.rifle = (mag, signs.spare, self.rifle.2 + 1),
            // What it did since then counts, or it would load for ever, or pull the trigger of an empty rifle.
            None if self.rifle.2 >= 2 => {
                if self.loads {
                    self.rifle.0 = 30;
                }
                self.rifle.0 = self.rifle.0.saturating_sub(self.fires / 3);
                (signs.mag, signs.spare) = (Some(self.rifle.0), self.rifle.1);
            }
            None => self.rifle.2 = 0,
        }
    }

    pub fn turn_of(&mut self, game: &mut Battle, senses: &mut dyn Senses, frame: &GameFrame, audio: &[i16], known: usize, told: Told, trace: bool) -> Result<super::Shown, String> {
        let before = [game.player().x, game.player().z];
        let act = self.meets(game, senses, frame, audio, known, told, trace)?;
        let shown = game.act(&act)?;
        self.has_done(game, before, trace);
        Ok(shown)
    }

    /// The first half: it looks, listens and chooses, and does nothing yet.
    fn meets(&mut self, game: &mut Battle, senses: &mut dyn Senses, frame: &GameFrame, audio: &[i16], known: usize, told: Told, trace: bool) -> Result<Vec<StepInput>, String> {
        let begun = Instant::now();
        let since = |at: Instant| at.elapsed().as_secs_f32() * 1000.0;
        self.feet = game.signs_only.then(|| [game.player().x, game.player().z]);
        let mut signs = read_signs(frame);
        let straight = self.straight(frame, &signs);
        let frame = straight.as_ref().unwrap_or(frame);
        self.keeps_its_rifle(&mut signs);
        let compass = signs.heading;
        self.keeps_its_heading(&mut signs);
        let read = since(begun);
        let looks = Instant::now();
        // What its drone shows is not what lies before itself: of that only [`rooms_in::Rooms::from_above`] and [`rooms_in::Rooms::eye_above`] speak.
        let above = self.looks_from_above(frame);
        self.rooms.eye_above = (above && !signs.map_open && !told.people).then(|| senses.look_from_above(frame));
        let mut look = if signs.map_open || above || (told.people && told.things && told.ways) { Look::default() } else { senses.look_at_picture(frame) };
        self.as_wide(&mut look);
        let eyes = since(looks);
        // Nobody is told what the open map hides.
        for (on, kind) in [(told.people, SightKind::Person), (told.things, SightKind::Thing)] {
            if on && !signs.map_open && !above {
                look.sights.retain(|s| s.kind != kind);
                look.sights.extend(told_sights(game, kind));
            }
        }
        if told.people {
            look.maybe.clear();
        }
        self.rooms.from_above = if told.people { rooms_drone::told_from_above(game) } else { None };
        if told.ways && !above {
            look.ways = told_ways(game);
            self.rooms.told_stairs = if self.rooms.on { rooms_stairs::told_stairs(game) } else { None };
            self.rooms.told = self.rooms.places.then(|| rooms_in::told_gaps(game));
            self.rooms.place = (self.rooms.places && (self.rooms.task.is_some() || self.rooms.hold.is_some() || self.rooms.climb.is_some())).then(|| super::throw_plans::told_place(game, game.me)).flatten();
        }
        let listens = Instant::now();
        let pieces = self.hear(game, senses, audio, known, told.sounds, signs.heading);
        self.hears_answers = told.sounds;
        if told.sounds && self.others.is_some() {
            self.hears_voices(&game.mixer.heard[known.min(game.mixer.heard.len())..]);
        }
        let ears = since(listens);
        if on_trial("no-doubts") || above {
            look.maybe.clear();
        } else if !told.people {
            let (was, unsure, named) = (self.unsure.did, look.maybe.len(), if trace { look.sights.clone() } else { Vec::new() });
            self.asks_ears_and_steps(frame, &signs, &mut look);
            if trace && unsure > 0 {
                // Of those the ear or his steps spoke for, and of those nothing spoke for, how many are truly somebody.
                let there = told_sights(game, SightKind::Person);
                let right = |s: &[Sight]| s.iter().filter(|s| there.iter().any(|t| same_sight(*t, **s))).count();
                let now = self.unsure.did;
                let new: Vec<Sight> = look.sights.iter().filter(|s| !named.contains(s)).copied().collect();
                eprintln!("[BATTLE UNSURE] t{} heard {} moved {} right {}/{} left {}/{}", game.step, now[1] - was[1], now[2] - was[2], right(&new), new.len(), right(&look.maybe), look.maybe.len());
            }
            if trace {
                let there = told_sights(game, SightKind::Person);
                for (s, stands, heard) in &self.unsure.crossed {
                    eprintln!("[BATTLE CROSSED] t{} stands {stands:.0} m, heard {heard:.0} m, truly {}", game.step, if there.iter().any(|t| same_sight(*t, *s)) { "somebody" } else { "nobody" });
                }
                for s in named.iter().filter(|s| s.kind == SightKind::Person && !look.sights.contains(s)) {
                    eprintln!("[BATTLE NOBODY] t{} left alone, truly {}", game.step, if there.iter().any(|t| same_sight(*t, *s)) { "somebody" } else { "nobody" });
                }
            }
        }
        self.sees_who_shines(frame, signs.map_open || above, &mut look);
        if game.config.armbands && !signs.map_open {
            self.reads_bands(game, frame, &look);
        }
        if trace {
            self.count(game, frame, &signs, compass, (!above).then_some(&look), known);
        }
        if let Some(pace) = self.pace {
            let compares = self.behind.compares() && !signs.map_open;
            self.thinks = pace.steps_and(!signs.map_open, pieces, if compares { behind::PAIR_MS } else { 0 });
        }
        let chooses = Instant::now();
        let before = self.risk;
        let caught = self.caught.times;
        let threw = self.thrown.times;
        let (houses, turned) = ((self.searched.len(), self.not_in.len()), (self.round_it.0, self.round_it.1));
        self.behind.moved = false;
        self.behind.fresh.clear();
        // What comes from a drone has its own ways in, and is never mixed with what lies before him.
        self.scouts_from_above(game, told.people);
        self.takes_its_pictures(game);
        let was_ready = self.ready;
        let held = if was_ready { StepInput { buttons: vec!["1".into()], ..StepInput::wait(1) } } else { self.leans_meanwhile() };
        self.ready = false;
        let mut act = self.decide(frame, &signs, &look);
        // And wherever somebody is before it or was heard close by a moment ago: a rifle that hangs comes too late.
        let near = self.rooms.places && game.config.inertia && !self.third && signs.mag.is_some() && !self.hurry && self.own.arms > if was_ready { 0.1 } else { 0.3 } && !on_trial("carries-it-low");
        let heard = || [(NoiseKind::Shot, 45.0), (NoiseKind::Steps, 18.0), (NoiseKind::Reload, 18.0)].into_iter().any(|(k, reach)| self.sounds.beliefs(k, self.now).iter().any(|b| b.age < 3.0 && b.metres < reach));
        let ready = self.ready || near && (look.sights.iter().any(|s| s.kind == SightKind::Person) || self.hurt_at.is_some_and(|t| self.now < t + 90) || heard());
        if ready {
            self.ready = with_the_rifle_up(&mut act, was_ready);
        }
        if near {
            // The first round waits until the rifle is where it looks.
            if let Some(k) = act.iter().position(|s| s.presses("0")) {
                let wait = self.own.comes_up_in(act[..k].iter().map(|s| s.repeat.0).sum::<u32>() + if was_ready { self.thinks } else { 0 });
                if wait > 0 && act[k].presses("1") {
                    let keys: Vec<String> = act[k].keys.iter().filter(|k| matches!(k.as_str(), "q" | "e")).cloned().collect();
                    act.insert(k, StepInput { keys, buttons: vec!["1".into()], ..StepInput::wait(wait.min(8)) });
                }
            }
        }
        if trace && !self.behind.fresh.is_empty() {
            // What it takes for cover, and how much of that would stop a round.
            let named: Vec<_> = self.behind.fresh.iter().filter(|u| u.stops && u.way().1 < super::cover_drills::ASKED_M).collect();
            eprintln!("[BATTLE STANDS] t{} stop a round {}/{}", game.step, named.iter().filter(|u| super::cover_drills::meets(game, u).is_some()).count(), named.len());
        }
        if trace && self.behind.moved {
            // Whether anybody is where it believes somebody to be, as the island knows it.
            let there: Vec<_> = in_picture(game).iter().filter(|s| s.0 == SightKind::Person).map(|s| format!("{:.0} deg {:.0} m", super::senses::turn_to(game, s.1, s.2).0.to_degrees(), s.3)).collect();
            let said: Vec<_> = self.shown.iter().filter(|s| s.kind == SightKind::Person).map(|s| format!("{:.0} deg", s.right.to_degrees())).collect();
            let keys: Vec<_> = act.iter().flat_map(|s| s.keys.iter().map(String::as_str).chain(s.buttons.iter().map(|b| if b == "0" { "FIRE" } else { "aim" }))).fold(Vec::new(), |mut all, k| { if all.last() != Some(&k) { all.push(k) } all });
            eprintln!("[BATTLE COVER] t{} health {:.0} sees {said:?} there {there:?} {} -> {keys:?}", game.step, game.player().health, self.behind.says());
            if let Some(way) = self.behind.hides_from() {
                eprintln!("[BATTLE SIDES] t{} {}", game.step, super::cover_drills::sides_of(game, way).says());
            }
        }
        if trace && (self.searched.len(), self.not_in.len()) != houses && !(self.not_in.is_empty() && self.searched.len() == houses.0) {
            // It has done with a house. Was it in one, and what lies there still?
            let me = game.player();
            let near = game.houses.iter().min_by(|a, b| { let d = |h: &super::rooms::House| ((h.lo[0] + h.hi[0]) / 2.0 - me.x).hypot((h.lo[1] + h.hi[1]) / 2.0 - me.z); d(a).total_cmp(&d(b)) });
            if let Some(h) = near {
                let lies = |storey: u32| game.loot.iter().filter(|l| !l.taken && h.storey_at([l.x, l.y + 0.1, l.z]) == Some(storey)).count();
                let rifles = game.loot.iter().filter(|l| !l.taken && l.kind == super::world::LootKind::Rifle && h.storey_at([l.x, l.y + 0.1, l.z]).is_some()).count();
                eprintln!("[BATTLE HOUSE] t{} {} (open {turned:?}) takes itself to be inside {} truly {:?} of {} storeys, {:.1} m from its middle, armed {}, left there {} below {} above, rifles {rifles}", game.step, if self.searched.len() > houses.0 { "searched" } else if self.searched.len() < houses.0 { "not in it after all:" } else { "given up" }, self.indoors, h.storey_at([me.x, me.y + 0.1, me.z]), h.storeys, ((h.lo[0] + h.hi[0]) / 2.0 - me.x).hypot((h.lo[1] + h.hi[1]) / 2.0 - me.z), me.armed, lies(0), lies(1));
            }
        }
        if trace && game.step % 300 < 12 && !signs.map_open && self.on_the_island().is_some() {
            eprintln!("[BATTLE AREAS] t{} {}", game.step, self.areas_truly(game));
        }
        if trace && self.thrown.times > threw {
            let (me, at) = (game.player(), self.thrown.at);
            let off = game.others().filter(|f| f.alive).map(|f| (f.x - me.x - at[0]).hypot(f.z - me.z - at[1])).min_by(f32::total_cmp);
            eprintln!("[BATTLE THROWS] t{} to {:.0} m, the nearest truly {:.1} m from there, grenades {}", game.step, at[0].hypot(at[1]), off.unwrap_or(999.0), me.grenades);
        }
        if trace && self.caught.times > caught {
            eprintln!("[BATTLE CAUGHT] t{} at {:.1},{:.1}, for the {}. time", game.step, game.player().x, game.player().z, self.caught.times);
        }
        if self.pace.is_some() && (self.few_pictures || self.pictures_by_risk) {
            // As many came as the danger asked for at the look before.
            self.thinks += if self.few_pictures { Risk::Calm } else { before }.stale(game.step);
        }
        self.spent.push([eyes, ears, read + since(chooses)]);
        if self.thinks > 0 {
            act.insert(0, StepInput { repeat: Repeat(self.thinks), ..held });
        }
        self.own.counts_its_arms(&act, self.low);
        self.went = if self.holds_the_box() || self.flies_now() { vec![0.0; act.iter().map(|s| s.repeat.0 as usize).sum()] } else { heads(&act) };
        if trace && self.knew.is_some() {
            eprintln!("[BATTLE ADVICE] t{} {:?}", game.step, self.chose);
        }
        if std::env::var_os("BATTLE_ACTS").is_some() {
            let me = game.player();
            let say = |kind| self.sounds.belief(kind, self.now).map(|b| format!("{:.0} deg {:.2} {:.0} m {:.1} s", turn_between(me.yaw, b.at).to_degrees(), b.sure, b.metres, b.age));
            let short = look.ways.iter().step_by(4).map(|w| format!("{w:.0}")).collect::<Vec<_>>().join(",");
            eprintln!("[BATTLE WAY] t{} at {:.0},{:.0} height {:.1} yaw {:.0} next zone {:.0},{:.0} r {:.0} ways {short} want {:?} scan {:?}", game.step, me.x, me.z, me.y, me.yaw.to_degrees().rem_euclid(360.0), game.next_zone.x, game.next_zone.z, game.next_zone.r, self.want.map(|w| w.to_degrees() as i32), self.scan.map(|s| s.left));
            eprintln!(
                "[BATTLE ACT] t{} yaw {:.0} map {} things {} shot {:?} steps {:?} rounds {} search {} hold {} want {:?} listens {} -> {} steps, turns {:.0}, keys {:?} risk {:?} in a house {} openings {:?}",
                game.step, me.yaw.to_degrees(), signs.map_open, look.sights.iter().filter(|s| s.kind == SightKind::Thing).count(), say(NoiseKind::Shot), say(NoiseKind::Steps), self.rounds.fired, self.search,
                self.hold, self.want.map(|w| w.to_degrees() as i32), self.listens, self.went.len(), self.went.last().copied().unwrap_or(0.0).to_degrees(), act.iter().flat_map(|s| s.keys.iter()).collect::<Vec<_>>(), self.risk, self.indoors, self.holes.iter().map(|h| format!("{} {:.0} deg {:.1} m", if h.window { "window" } else { "door" }, h.right.to_degrees(), h.metres)).collect::<Vec<_>>()
            );
        }
        self.loud = act.iter().any(|s| s.presses("0") || ["w", "a", "s", "d"].iter().any(|k| s.has(k)));
        if trace && act.iter().any(|s| s.presses("0")) {
            // Was there anybody where it shoots?
            let (right, up): (i32, i32) = act.iter().take_while(|s| !s.presses("0")).fold((0, 0), |(x, y), s| (x + s.dx * s.repeat.0 as i32, y - s.dy * s.repeat.0 as i32));
            // From behind the shoulder the turn that meets him is another than the angle he is seen at.
            let (pitch, behind) = (game.looks_up(), game.third && self.third);
            let meets = |s: &(SightKind, f32, f32, f32)| {
                let (r, u) = super::senses::turn_to(game, s.1, s.2);
                if behind { super::tactics::round_the_shoulder(r, u, pitch, s.3) } else { (r, u) }
            };
            let near = in_picture(game).iter().filter(|s| s.0 == SightKind::Person).map(meets).map(|(r, u)| (r - right as f32 * RAD_PER_COUNT).hypot(u - up as f32 * RAD_PER_COUNT)).min_by(f32::total_cmp);
            eprintln!("[BATTLE FIRES] t{} somebody {}", game.step, near.map_or("nowhere".into(), |n| format!("{n:.3} rad beside it")));
        }
        self.keeps_still_picture(frame, &signs, &act);
        if self.told_all {
            game.signs_only = !self.looks_for_openings() && !self.behind.needs_picture;
        }
        Ok(act)
    }

    /// The other half: how far it came, when the act is done.
    fn has_done(&mut self, game: &Battle, before: [f32; 2], trace: bool) {
        if trace && game.zone.outside(game.player().x, game.player().z) > 0.0 {
            let me = game.player();
            eprintln!(
                "[BATTLE OUT] t{} {:.0} m outside, health {:.0}, want {:?}, scan {}, search {}, hold {}, stuck {}, meant {:.0} m, came {:.0} m, swims {}",
                game.step, game.zone.outside(me.x, me.z), me.health, self.want.map(|w| (w * 57.3) as i32), self.scan.is_some(), self.search, self.hold, self.stuck, self.meant,
                (me.x - before[0]).hypot(me.z - before[1]), me.swims
            );
        }
        if self.meant > 0.0 {
            let me = game.player();
            let came = (me.x - before[0]).hypot(me.z - before[1]);
            self.looks.runs.0 += u32::from(came > self.meant * 0.5);
            self.looks.runs.1 += 1;
            // Who plays by pictures sees that the next is as the last was, and asks the map. For who is told everything none is painted: he is told that as well. Without
            // it he ran against a desk for a minute and a half in three of 24 matches, as soon as rooms had furniture.
            if self.told_all && game.signs_only && self.meant > 0.8 && came < 0.15 && !me.swims && game.player().alive {
                (self.failed, self.legs, self.want, self.glance) = (self.last_way, 0, None, None);
            }
        }
    }

    /// What it is about, for somebody who looks for why it stands still.
    #[cfg(test)]
    pub(super) fn says(&self) -> String {
        format!("indoors {} search {} hold {} stuck {} after a thing {} wants {:?} house {:?} door {:?} out {}", self.indoors, self.search, self.hold, self.stuck, self.after_thing, self.want, self.wants_house, self.door.is_some(), self.got_out)
    }

    /// How the head went during the last act, step by step.
    pub fn went(&self) -> &[f32] {
        &self.went
    }

    /// Every stretch of the last act with a still head is heard by itself and goes into the memory with the direction it looked to.
    /// Says how many there were.
    fn hear(&mut self, game: &Battle, senses: &mut dyn Senses, audio: &[i16], known: usize, told: bool, heading: Option<f32>) -> usize {
        self.listen(told.then_some(game), senses, audio, game.step, known, heading)
    }

    /// `told`: the island that says what sounded, for a diagnosis; else its own ears.
    fn listen(&mut self, told: Option<&Battle>, senses: &mut dyn Senses, audio: &[i16], step: u64, known: usize, heading: Option<f32>) -> usize {
        // What was too short a piece to hear anything in goes before this one: who takes one short step after the other would else hear nothing at all.
        let (rest, old) = std::mem::take(&mut self.unheard);
        // Samples up to a step: there is no even number of them in one.
        let upto = |step: u64| step * u64::from(AUDIO_RATE) / u64::from(STEPS_PER_S);
        let long = |from: u64, to: u64| (upto(to) - upto(from)) as usize * 2;
        let fits = self.rooms.places && !rest.is_empty() && self.unheard_to + self.went.len() as u64 == step && old.len() == long(self.unheard_to - rest.len() as u64, self.unheard_to);
        let (went, joined);
        let (went, audio): (&[f32], &[i16]) = if fits {
            let end = rest.last().copied().unwrap_or(0.0);
            went = rest.iter().copied().chain(self.went.iter().map(|w| w + end)).collect::<Vec<_>>();
            joined = [old.as_slice(), audio].concat();
            (&went, &joined)
        } else {
            (&self.went, audio)
        };
        let steps = went.len();
        let begun = step - steps.min(step as usize) as u64;
        self.now = step;
        // The compass is that of the body; with the eyes aside the ears were aside too.
        let Some(heading) = heading.filter(|_| steps > 0).map(|h| h + self.peeked.unwrap_or(0.0)) else { return 0 };
        let sample = |step: usize| (begun + step as u64) * u64::from(AUDIO_RATE) / 30;
        let pieces = held(went);
        if self.rooms.places {
            let from = pieces.last().map_or(0, |p| p.0 + p.1).max(steps.saturating_sub(12));
            if from < steps && steps as u64 <= step && audio.len() == long(begun, step) {
                self.unheard = (went[from..].iter().map(|w| w - if from > 0 { went[from - 1] } else { 0.0 }).collect(), audio[long(begun, begun + from as u64)..].to_vec());
                self.unheard_to = step;
            }
        }
        for &(from, n, still_to_turn) in &pieces {
            let yaw = heading - still_to_turn;
            let range = sample(from)..sample(from + n);
            let cut = |s: u64| ((s - sample(0)) as usize * 2).min(audio.len());
            let noises = if let Some(game) = told { told_noises(&game.mixer.heard[if fits { known.saturating_sub(400) } else { known }..], range.clone(), yaw) } else { senses.listen_to_piece(&audio[cut(range.start)..cut(range.end)]) };
            for noise in noises {
                if self.is_a_mates_noise(&noise, yaw) || noise.kind != NoiseKind::Shot && self.others.is_some() && self.has_answered_from(yaw + middle_of_best(&noise)) {
                    continue;
                }
                if noise.kind == NoiseKind::Reload {
                    self.rounds.loaded();
                }
                let noise = match self.here().filter(|_| self.reads_the_ground) {
                    Some(here) => super::ground_sense::narrowed(&noise, yaw, here, self.cell_m(), &|p| self.chart.land(p)),
                    None => noise,
                };
                self.sounds.add(&noise, yaw, begun + (from + n) as u64);
            }
        }
        // Its own feet sound like shots to a rule that only knows loudness; only standing still it counts, and only while somebody near shoots.
        if !self.loud && self.sounds.belief(NoiseKind::Shot, self.now).is_some_and(|b| b.metres < SHOTS_M && b.age < 3.0) {
            self.rounds.listen(audio, begun);
        }
        pieces.len()
    }

    /// The looks of its own matches with what was truly there, for tools/distill/island_eye.py to choose the limits on and to teach with: every look
    /// in which it or the truth has somebody, and every fifteenth of the others. `battle_looks` has people in far more of them than matches do.
    fn keep(&self, game: &Battle, frame: &GameFrame, look: &Look, out: &str) -> anyhow::Result<()> {
        let there = in_picture(game);
        let someone = there.iter().any(|s| s.0 == SightKind::Person) || look.sights.iter().any(|s| s.kind == SightKind::Person);
        if game.aloft().is_some() || !someone && self.spent.len() % 15 != 0 {
            return Ok(());
        }
        let open = |end: &str| std::fs::OpenOptions::new().create(true).append(true).open(format!("{out}.{end}"));
        open("rgb")?.write_all(&frame.rgb[SKY_ROWS * PATCH * frame.width as usize * 3..])?;
        let of = |kind: SightKind| there.iter().filter(|s| s.0 == kind).map(|s| [s.1, s.2, s.3]).collect::<Vec<_>>();
        let said: Vec<Sight> = look.sights.iter().filter(|s| s.kind == SightKind::Person).copied().collect();
        let invented = said.iter().filter(|s| !told_sights(game, SightKind::Person).iter().any(|t| same_sight(*t, **s))).count();
        let shown: Vec<_> = people_shown(game).iter().map(|s| serde_json::json!([s.x, s.y, s.metres, s.points, s.part, game.fighters[s.who].stance])).collect();
        writeln!(open("jsonl")?, "{}", serde_json::json!({"people": of(SightKind::Person), "things": of(SightKind::Thing), "dead": dead_in_picture(game), "shown": shown, "third": game.third, "ways": told_ways(game), "seed": game.seed, "step": game.step, "said": said.len(), "invented": invented, "each": if someone { 1 } else { 15 }}))?;
        Ok(())
    }

    fn count(&mut self, game: &Battle, frame: &GameFrame, signs: &Signs, compass: Option<f32>, look: Option<&Look>, known: usize) {
        // None: it looked at the picture of its drone, and was asked for nothing about itself.
        let looked = look.filter(|_| !signs.map_open);
        let me = game.player();
        let mut said = vec![
            signs.heading.is_some_and(|h| turn_between(h, me.yaw).abs() < 0.02),
            (signs.health - me.health).abs() < 1.5,
            signs.medkits == me.medkits,
            signs.mag == me.armed.then_some(me.mag),
            signs.clock == Some({ let (shrinks, left) = game.zone_clock_s(); (left.ceil() as u32, shrinks) }),
        ];
        if signs.map_open && game.config.size_m > MAP_NEAR_M {
            let cell = MAP_NEAR_M / GRID as f32;
            if let Some((a, b)) = signs.tile {
                let half = MAP_NEAR_M / 2.0;
                said.push((a, b) == game.tile() && read_place(frame, signs.heading.unwrap_or(0.0)).is_some_and(|p| (p.0 * cell + a as f32 * half - me.x).hypot(p.1 * cell + b as f32 * half - me.z) < 1.5 * cell));
            } else {
                let part = game.config.size_m / GRID as f32;
                said.push(self.zone_on(frame).is_some_and(|z| (z.0 * part - game.next_zone.x).hypot(z.1 * part - game.next_zone.z) < 1.5 * part));
            }
        } else if signs.map_open {
            let scale = game.config.size_m / GRID as f32;
            let whole = super::player::Whole { place: (me.x / scale, me.z / scale), next_zone: (game.next_zone.x / scale, game.next_zone.z / scale, 0.0) };
            let near = |a: (f32, f32), b: (f32, f32)| apart(a, b) < 1.5;
            let seen = read_map(frame, signs.heading.unwrap_or(0.0));
            said.push(seen.is_some_and(|m| near(m.place, whole.place)));
            said.push(seen.is_some_and(|m| near((m.next_zone.0, m.next_zone.1), (whole.next_zone.0, whole.next_zone.1))));
        }
        let part = |look: &Look, kind: SightKind| {
            let sensed: Vec<Sight> = look.sights.iter().filter(|s| s.kind == kind).copied().collect();
            matched(&told_sights(game, kind), &sensed, same_sight)
        };
        let mut now = Looks { signs: (said.iter().filter(|s| **s).count() as u32, said.len() as u32), ..Looks::default() };
        // What is near enough to matter and came while the head was still: does it know from where? Believing in something that is not there counts too.
        let still: Vec<_> = held(&self.went);
        let begun = game.step - self.went.len().min(game.step as usize) as u64;
        let sample = |step: usize| (begun + step as u64) * u64::from(AUDIO_RATE) / 30;
        for kind in NoiseKind::ALL {
            let reach = if kind == NoiseKind::Shot { SHOTS_M } else { 40.0 };
            let there = game.mixer.heard[known..].iter().filter(|h| !h.own && kind_of(h.kind) == Some(kind) && h.distance_m < reach && still.iter().any(|(from, n, _)| (sample(*from)..sample(from + n)).contains(&h.sample)));
            let loudest = there.max_by(|a, b| a.level.total_cmp(&b.level));
            let belief = self.sounds.belief(kind, self.now).filter(|b| b.metres < reach && b.age * 30.0 < self.went.len() as f32);
            let right = matches!((loudest, belief), (Some(h), Some(b)) if turn_between(h.world, b.at).abs() < SAME_SIDE);
            now.sounds.0 += u32::from(right);
            now.sounds.1 += u32::from(loudest.is_some() || belief.is_some());
        }
        // Where several shoot: how many of them does it know of?
        let mut shooters: Vec<(usize, f32)> = Vec::new();
        for h in game.mixer.heard[known..].iter().filter(|h| !h.own && kind_of(h.kind) == Some(NoiseKind::Shot) && h.distance_m < SHOTS_M && still.iter().any(|(from, n, _)| (sample(*from)..sample(from + n)).contains(&h.sample))) {
            if shooters.iter().all(|(by, at)| *by != h.by && turn_between(*at, h.world).abs() > 0.3) {
                shooters.push((h.by, h.world));
            }
        }
        if shooters.len() > 1 {
            let believed: Vec<f32> = self.sounds.beliefs(NoiseKind::Shot, self.now).into_iter().filter(|b| b.age * 30.0 < self.went.len() as f32).map(|b| b.at).collect();
            now.shooters = matched(&shooters.iter().map(|s| s.1).collect::<Vec<_>>(), &believed, |a, b| turn_between(a, b).abs() < SAME_SIDE);
        }
        if let Some(look) = looked {
            let ways = told_ways(game);
            now.people = part(look, SightKind::Person);
            now.things = part(look, SightKind::Thing);
            now.open = (ways.iter().zip(&look.ways).filter(|(a, b)| same_way(**a, **b)).count() as u32, WAYS as u32);
        }
        eprintln!(
            "[BATTLE LOOK] t{} signs {}/{} people {}/{} things {}/{} open {}/{} sounds {}/{} shooters {}/{} heading {}/1 compass {}/1",
            game.step, now.signs.0, now.signs.1, now.people.0, now.people.1, now.things.0, now.things.1, now.open.0, now.open.1, now.sounds.0, now.sounds.1, now.shooters.0, now.shooters.1, u32::from(said[0]), u32::from(compass.is_some_and(|h| turn_between(h, me.yaw).abs() < 0.02))
        );
        if game.config.body_camera {
            // What is on every gun that somebody carries, for a count outside that has rules of its own: gun:sight,muzzle,grip,magazine,rail.
            let carried: std::collections::BTreeSet<String> = (0..game.fighters.len()).filter(|i| game.fighters[*i].alive).map(|i| game.holds(i)).flat_map(|h| h.hand.into_iter().chain(h.other)).map(|p| format!("{}:{}", p.gun, p.parts.0.map(|k| k.to_string()).join(","))).collect();
            eprintln!("[BATTLE FIT] t{} {}", game.step, carried.into_iter().collect::<Vec<_>>().join(" "));
        }
        if let Some((out, look)) = std::env::var_os("BATTLE_KEEPS").zip(looked) {
            if let Err(e) = self.keep(game, frame, look, &out.to_string_lossy()) {
                eprintln!("[BATTLE KEEPS] {e:#}");
            }
        }
        let all = &mut self.looks;
        for (all, one) in [(&mut all.signs, now.signs), (&mut all.people, now.people), (&mut all.things, now.things), (&mut all.open, now.open), (&mut all.sounds, now.sounds), (&mut all.shooters, now.shooters)] {
            all.0 += one.0;
            all.1 += one.1;
        }
    }
}

/// A run that ends so near to the middle of a house may have gone through its door. Rooms begin up to eight metres from the middle, and on the map
/// of the big island a place is known within three.
const AT_THE_DOOR_M: f32 = 12.0;

/// Somebody farther from the middle of the picture than this (radians) is turned to before the first round, when seen from behind the shoulder.
const TURNS_FIRST: f32 = 0.2;

/// Few rounds in the rifle and more beside it.
fn nearly_empty(signs: &Signs) -> bool {
    signs.mag.is_some_and(|m| m < if signs.single { 5 } else { 12 }) && signs.spare > 0
}

/// Whatever the feet and the head do, the hands load. It loaded only at one place of its rules, and much comes before that place: two of the best matches
/// spent 705 of 1,248 s and 515 of 1,301 s with an empty rifle, the first with 130 rounds beside it (seen in their films, 2026-12-30). Only an empty one:
/// for two to three seconds it cannot shoot, and who appears then would be met with the rounds that are left.
fn loads_as_it_goes(signs: &Signs, act: &mut Vec<StepInput>) {
    // Control and Alt take the letter for themselves, in the step after them as well; a vault, a kit and the map want the hands.
    let busy = |s: &StepInput| s.presses("0") || ["r", "LeftControl", "LeftAlt", "GraveAccent", "7", "m", "f", "g", "Space"].iter().any(|k| s.has(k));
    if act.is_empty() || signs.mag != Some(0) || signs.spare == 0 || act.iter().any(busy) {
        return;
    }
    let mut first = act[0].clone();
    act[0].repeat.0 -= 1;
    if act[0].repeat.0 == 0 {
        act.remove(0);
    }
    first.repeat = Repeat(1);
    // With the key for haste held the old magazine would be thrown away.
    first.keys.retain(|k| k != "LeftShift");
    first.keys.push("r".into());
    act.insert(0, first);
}

/// What was seen from behind the shoulder as the eye would see it. How far a thing on the ground lies its place in the picture says; of people
/// nobody knows, and twenty metres are taken: at ten the shot is a degree beside the middle, at forty a quarter.
fn from_the_eye(look: &Look) -> Look {
    const BACK: f32 = 2.7;
    let of = |s: &Sight| {
        let far = match s.kind {
            SightKind::Thing => (1.98 / (-s.up).max(0.06).tan()).clamp(3.2, 28.0),
            SightKind::Person => 20.0,
        };
        let (ahead, aside, over) = (far * s.right.cos() - BACK, far * s.right.sin() + 0.3, far * s.up.tan() + 0.4);
        let right = aside.atan2(ahead);
        Sight { kind: s.kind, right, up: (over / ahead.hypot(aside)).atan() }
    };
    Look { sights: look.sights.iter().map(of).collect(), ways: look.ways.clone(), maybe: look.maybe.iter().map(of).collect() }
}

/// What the camera on his chest saw as the eye over it would, from where the rounds begin. Of people of whom it does not know how far off they are sixteen
/// metres are taken: nearer he is so large that a hand's breadth too high still meets him.
fn from_his_chest(look: &Look, away: &dyn Fn(f32) -> Option<f32>) -> Look {
    const UNDER: f32 = super::world::EYE[0] - super::bodycam::STANDS_HIGH;
    let of = |s: &Sight| {
        let far = match s.kind {
            SightKind::Thing => (super::bodycam::STANDS_HIGH / (-s.up).max(0.05).tan()).clamp(1.0, 28.0),
            SightKind::Person => away(s.right).unwrap_or(16.0).clamp(3.0, 90.0),
        };
        Sight { up: (s.up.tan() - UNDER / far).atan(), ..*s }
    };
    Look { sights: look.sights.iter().map(of).collect(), ways: look.ways.clone(), maybe: look.maybe.iter().map(of).collect() }
}

/// The way of the head over an act, step by step.
/// The same act with the rifle kept at the shoulder: the hand is half as fast then, and what it has to do in one step may take two. Let go after a moment the
/// button would take the sights up instead, so it is held for some steps at the least. False: this act needs both hands, and stays as it is.
fn with_the_rifle_up(act: &mut Vec<StepInput>, was: bool) -> bool {
    const AT_LEAST: u32 = 9;
    let may = |s: &StepInput| s.keys.iter().all(|k| matches!(k.as_str(), "w" | "a" | "s" | "d" | "q" | "e" | "f" | "LeftControl")) && s.buttons.iter().all(|b| b == "0" || b == "1") && s.scroll == 0;
    if !act.iter().all(may) {
        return false;
    }
    let (dx, dy) = (super::MAX_DX, super::MAX_DY);
    *act = std::mem::take(act).into_iter().flat_map(|mut s| {
        if s.presses("1") {
            return vec![s];
        }
        s.buttons.push("1".into());
        let (x, y) = (s.dx * 2, s.dy * 2);
        (s.dx, s.dy) = (x.clamp(-dx, dx), y.clamp(-dy, dy));
        let more = (x - s.dx, y - s.dy);
        if more == (0, 0) { vec![s] } else { vec![s.clone(), StepInput { dx: more.0, dy: more.1, ..s }] }
    }).collect();
    let long: u32 = act.iter().map(|s| s.repeat.0).sum();
    if !was && long < AT_LEAST {
        act.push(StepInput { buttons: vec!["1".into()], ..StepInput::wait(AT_LEAST - long) });
    }
    true
}

fn heads(act: &[StepInput]) -> Vec<f32> {
    let mut at = 0.0;
    act.iter()
        .flat_map(|s| std::iter::repeat_n(s.dx as f32 * RAD_PER_COUNT * if s.presses("1") { 0.5 } else { 1.0 }, s.repeat.0 as usize))
        .map(|by| {
            at += by;
            at
        })
        .collect()
}

/// Plays a match on until it ends or `until` steps have gone.
pub fn play_on(game: &mut Battle, player: &mut Survivor, senses: &mut dyn Senses, until: u64, told: Told, trace: bool) -> Result<u32, String> {
    player.told_all = told.people && told.things && told.ways;
    game.signs_only = player.told_all && !player.looks_for_openings() && !player.behind.needs_picture;
    senses.painted(game.config.drawn());
    // What sounded during its last act is still in its ears when it goes on.
    let (mut audio, before) = std::mem::take(&mut player.in_ears);
    let mut known = if audio.is_empty() { game.mixer.heard.len() } else { before };
    let (mut frame, mut acts) = (game.frame(), 0);
    while !game.over() && game.step < until {
        let now = game.mixer.heard.len();
        let shown = player.turn_of(game, senses, &frame, &audio, known, told, trace)?;
        (frame, audio, known, acts) = (shown.frame, shown.audio, now, acts + 1);
    }
    (game.signs_only, player.told_all) = (false, false);
    player.in_ears = (audio, known);
    Ok(acts)
}

/// The way that the ear holds for likeliest, from where it looks.
fn middle_of_best(noise: &super::hearing::Noise) -> f32 {
    noise.chances.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0.0, |(i, _)| super::hearing::middle_of(i))
}

#[cfg(test)]
mod tests {
    use super::super::hearing::Noise;
    use super::super::senses::Numb;
    use super::super::{check_act, BattleConfig, Level};
    use super::super::senses::way_at;
    use super::*;

    fn play(seed: u64, told: Told) -> (Battle, Survivor) {
        let mut game = Battle::new(seed, BattleConfig { bots: 60, first_wait_s: 30.0, ..BattleConfig::default() });
        let mut player = Survivor::default();
        play_on(&mut game, &mut player, &mut Numb, u64::MAX, told, true).unwrap();
        (game, player)
    }

    #[test]
    fn it_knows_from_where_it_looks() {
        use rayon::prelude::*;
        // It pressed the key while it still hung under its canopy, the island did not hear it there, and from then on every look was taken for the other
        // one: whole matches were played by the eye by a player who meant to look over its shoulder.
        [977_101u64, 977_102, 977_103].into_par_iter().for_each(|seed| {
            let mut game = Battle::new(seed, BattleConfig { bots_play: Level::High, ..BattleConfig::official_close() });
            let (mut player, told) = (Survivor::of(&game.config), Told { people: true, things: true, ways: true, sounds: true });
            for until in (2..=6).map(|k| k * 900) {
                play_on(&mut game, &mut player, &mut Numb, until, told, false).unwrap();
                assert!(game.over() || game.third == player.third, "seed {seed} at {}", game.step);
            }
        });
    }

    #[test]
    fn being_told_everything_is_counted_as_all_right() {
        let (game, player) = play(2, Told { people: true, things: true, ways: true, sounds: true });
        assert!(game.over());
        for (right, asked) in [player.looks.people, player.looks.things, player.looks.open] {
            assert_eq!(right, asked, "{:?}", player.looks);
        }
        // Several who shoot at once still run together in its memory.
        assert!(player.looks.sounds.0 as f32 > 0.6 * player.looks.sounds.1 as f32, "{:?}", player.looks.sounds);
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
        let signs = Signs { heading: Some(1.0), health: 100.0, mag: Some(30), spare: 30, ..Signs::default() };
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let foe = Sight { kind: SightKind::Person, right: 0.3, up: -0.05 };
        let there = Look { sights: vec![foe], ways: Vec::new(), ..Look::default() };
        let act = Survivor::default().decide(&blank, &signs, &there);
        check_act(&act).unwrap();
        assert!((act.iter().map(|s| s.dx).sum::<i32>() as f32 * RAD_PER_COUNT - 0.3).abs() < 1e-3);
        assert!(act.iter().map(|s| s.dy).sum::<i32>() > 0 && act.iter().any(|s| s.presses("0")));
        assert!(!act.last().unwrap().presses("1"), "the next look is not magnified");
        let unarmed = Signs { mag: None, ..signs };
        assert!(Survivor::default().decide(&blank, &unarmed, &there).iter().all(|s| !s.presses("0")));
    }

    #[test]
    fn inside_a_wide_zone_it_does_not_run_on_to_a_house_far_away() {
        let mut far = 0;
        for seed in 0..8 {
            let went = [false, true].map(|settles| {
                let mut game = Battle::new(seed, BattleConfig { bots: 1, ..BattleConfig::default() });
                (game.fighters[1].alive, game.map_open) = (false, true);
                let me = &mut game.fighters[0];
                (me.armed, me.mag, me.spare) = (true, 30, 90);
                let (x, z) = (me.x, me.z);
                // It stands at 0.7 of the way out; the middle lies towards the middle of the island.
                let (dx, dz) = (400.0 - x, 400.0 - z);
                let far = dx.hypot(dz).max(1.0);
                (game.next_zone.r, game.next_zone.x, game.next_zone.z) = (200.0, x + dx / far * 140.0, z + dz / far * 140.0);
                let near = game.blocks.iter().filter(|b| b.solid == super::super::world::Solid::Roof).any(|b| ((b.lo[0] + b.hi[0]) / 2.0 - x).hypot((b.lo[1] + b.hi[1]) / 2.0 - z) < 55.0);
                let mut player = Survivor { settles, now: 9000, ..Survivor::default() };
                let frame = game.frame();
                let act = player.decide(&frame, &read_signs(&frame), &Look::default());
                check_act(&act).unwrap();
                (near, player.hold > 0, player.settled)
            });
            if !went[0].0 {
                far += 1;
                assert_eq!((went[0].1, went[1].1), (false, true), "seed {seed}");
                assert_eq!((went[0].2, went[1].2), (0, 1), "the log says so");
            }
        }
        assert!(far >= 2, "{far} places without a house nearby");
    }

    #[test]
    fn without_a_rifle_it_does_not_wait_beside_houses_it_could_not_get_into() {
        for (armed, waits) in [(false, false), (true, true)] {
            let mut game = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::default() });
            (game.fighters[1].alive, game.map_open) = (false, true);
            (game.fighters[0].armed, game.fighters[0].mag, game.fighters[0].spare) = (armed, 30, 90);
            let (x, z) = (game.fighters[0].x, game.fighters[0].z);
            (game.next_zone.r, game.next_zone.x, game.next_zone.z) = (300.0, x, z);
            let mut player = Survivor { vaults: true, now: 9000, ..Survivor::default() };
            let frame = game.frame();
            let signs = Signs { clock: Some((200, false)), ..read_signs(&frame) };
            player.decide(&frame, &signs, &Look::default());
            // Everything there is it has tried, and every door was shut to it.
            let all = player.chart.houses.clone();
            assert!(all.len() > 5);
            (player.not_in, player.want, player.hold, player.ran, player.wants_into) = (all, None, 0, None, None);
            player.decide(&frame, &signs, &Look::default());
            assert_eq!(player.not_in.is_empty(), !waits, "armed {armed}");
            assert!(waits || player.wants_into.is_some());
        }
    }

    #[test]
    fn it_leaves_the_line_of_fire_on_the_side_without_a_wall() {
        let signs = Signs { heading: Some(1.0), health: 60.0, mag: Some(30), spare: 90, hurt: true, ..Signs::default() };
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        for (from, wall_left) in [(0.0f32, true), (0.0, false), (1.0, true), (-1.0, false)] {
            let mut player = Survivor { now: 500, covers: true, ..Survivor::default() };
            let i = ((from + PI) / TAU * super::super::hearing::WAYS_ROUND as f32) as usize;
            heard(&mut player, Noise { kind: NoiseKind::Shot, metres: 60.0, up: 0.0, sure: 1.0, chances: std::array::from_fn(|k| if k == i { 0.0 } else { -9.0 }), tone: [0.0; super::super::hearing::TONES], on: [0.0; 12], within: 0.0 }, 1.0);
            let ways = (0..WAYS).map(|k| if (way_at(k) < 0.0) == wall_left { 0.3 } else { 10.0 }).collect();
            let act = player.decide(&blank, &signs, &Look { sights: Vec::new(), ways, ..Look::default() });
            assert!(act.iter().any(|s| s.has("LeftShift")));
            // Turned towards the open side, or straight on where the shot came from the side.
            assert!(if wall_left { turned(&act) > -0.6 } else { turned(&act) < 0.6 }, "shot at {from}, wall left {wall_left}: {}", turned(&act));
        }
    }

    #[test]
    fn a_map_it_cannot_see_is_not_asked_for_ever() {
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let signs = Signs { heading: Some(1.0), health: 100.0, mag: Some(30), spare: 90, ..Signs::default() };
        let mut player = Survivor::default();
        let acts: Vec<_> = (0..6).map(|_| player.decide(&blank, &signs, &Look::default())).collect();
        assert!(acts.iter().filter(|act| act.iter().any(|s| s.has("m"))).count() >= 4 && acts.iter().any(|act| turned(act).abs() > 0.1), "{acts:?}");
    }

    #[test]
    fn the_way_that_did_not_let_it_through_is_not_run_again() {
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![90; 1024 * 576 * 3] };
        let signs = Signs { heading: Some(1.0), health: 100.0, mag: Some(30), spare: 90, ..Signs::default() };
        let ways = || Look { sights: Vec::new(), ways: (0..WAYS).map(|i| if way_at(i).abs() < 0.12 { 9.0 } else { 4.0 }).collect(), ..Look::default() };
        for (recalls, again) in [(false, true), (true, false)] {
            let mut player = Survivor { recalls, want: Some(1.0), legs: 5, towards: 1.0, ..Survivor::default() };
            assert!(player.decide(&blank, &signs, &ways()).iter().any(|s| s.has("LeftShift")), "it runs");
            // The same picture: it stands where it stood.
            let next = player.decide(&blank, &signs, &ways());
            assert_eq!(next.iter().any(|s| s.has("LeftShift")), again, "recalls {recalls}: {next:?}");
            if recalls {
                player.shut.extend(player.failed.take());
                let act = player.go(1.0, 1.0, &ways().ways);
                assert!(act.iter().all(|s| !s.has("LeftShift")) || turned(&act).abs() > 0.3, "{act:?}");
            }
        }
    }

    #[test]
    fn a_compass_it_cannot_read_does_not_hold_it_for_ever() {
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let signs = Signs { heading: None, health: 100.0, mag: Some(30), spare: 90, ..Signs::default() };
        let mut player = Survivor { hold: 2, ..Survivor::default() };
        let act = player.decide(&blank, &signs, &Look::default());
        check_act(&act).unwrap();
        assert!(turned(&act).abs() > 0.1, "{act:?}");
    }

    #[test]
    fn danger_is_told_apart_and_pictures_come_as_often_as_it_asks() {
        let mut player = Survivor { now: 900, ..Survivor::default() };
        let person = Look { sights: vec![super::super::senses::Sight { kind: SightKind::Person, right: 0.1, up: 0.0 }], ..Look::default() };
        assert_eq!(player.risk_of(&Signs::default(), &Look::default()), Risk::Calm);
        assert_eq!(player.risk_of(&Signs::default(), &person), Risk::Fight);
        assert_eq!(player.risk_of(&Signs { hurt: true, ..Signs::default() }, &Look::default()), Risk::Fight);
        player.now += 4 * 30;
        assert_eq!(player.risk_of(&Signs::default(), &Look::default()), Risk::Alert);
        player.now += 8 * 30;
        assert_eq!(player.risk_of(&Signs::default(), &Look::default()), Risk::Calm);
        // In a second so many steps have a new picture.
        for risk in [Risk::Calm, Risk::Alert, Risk::Fight] {
            assert_eq!((0..30).filter(|s| risk.stale(*s) == 0).count() as u32, risk.pictures(), "{risk:?}");
        }
        // A run is cut, a burst is not.
        player.risk = Risk::Fight;
        player.on_the_way = true;
        let mut run = vec![StepInput { repeat: Repeat(40), ..StepInput::hold(&["w", "LeftShift"], 1) }];
        player.meant = 8.0;
        player.cuts_a_run(&mut run);
        assert_eq!((run[0].repeat.0, player.meant), (10, 2.0));
        let mut burst = vec![StepInput { buttons: vec!["0".into()], repeat: Repeat(20), ..Default::default() }];
        player.cuts_a_run(&mut burst);
        assert_eq!(burst[0].repeat.0, 20);
        // Away from a pin it runs all of it.
        player.on_the_way = false;
        let mut away = vec![StepInput { repeat: Repeat(40), ..StepInput::hold(&["w", "LeftShift"], 1) }];
        player.cuts_a_run(&mut away);
        assert_eq!(away[0].repeat.0, 40);
    }

    #[test]
    fn not_knowing_what_it_has_it_tries_one_way_to_heal_after_the_other_and_remembers_what_did_nothing() {
        let mut player = Survivor { like: true, ..Survivor::default() };
        let key = |act: Vec<StepInput>| act[0].keys[0].clone();
        // As the match asks it: a picture in which its health is read and the number of its kits is not.
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let signs = |health: f32| Signs { heading: Some(1.0), health, health_read: true, ..Signs::default() };
        let asks = |player: &mut Survivor, health: f32| {
            player.now += 200;
            key(player.decide(&blank, &signs(health), &Look::default()))
        };
        assert_eq!((0..4).map(|_| asks(&mut player, 40.0)).collect::<Vec<_>>(), ["8", "7", "9", "GraveAccent"]);
        // There is nothing: it goes on, and tries again after a minute.
        assert_eq!((0..3).map(|_| asks(&mut player, 40.0)).collect::<Vec<_>>(), ["m"; 3]);
        player.now += 1800;
        assert_eq!(asks(&mut player, 40.0), "8");
        // What helped is used again, also when it made it whole and the next wound comes much later.
        let mut player = Survivor { like: true, ..Survivor::default() };
        assert_eq!([30.0, 100.0, 30.0].map(|health| asks(&mut player, health)), ["8", "m", "8"]);
        // A bar that was not read heals nobody.
        let mut player = Survivor { like: true, now: 200, ..Survivor::default() };
        assert_eq!(key(player.decide(&blank, &Signs { health_read: false, ..signs(40.0) }, &Look::default())), "m");
    }

    #[test]
    fn it_plays_on_the_official_screen_as_well() {
        let config = BattleConfig { official_screen: true, bots: 30, ..BattleConfig::official_like() };
        let mut game = Battle::new(14, config);
        let mut player = Survivor::of(&config);
        assert!(player.third);
        let told = Told { people: true, things: true, ways: true, sounds: true };
        let (mut frame, mut audio, mut known) = (game.frame(), Vec::new(), 0);
        while !game.over() && game.step < 3600 {
            let heard = game.mixer.heard.len();
            let shown = player.turn_of(&mut game, &mut super::super::senses::Numb, &frame, &audio, known, told, false).unwrap();
            (frame, audio, known) = (shown.frame, shown.audio, heard);
        }
        assert!(game.aloft().is_none());
        assert!(game.truth().rifle_s.is_some(), "{:?}", game.truth());
    }

    #[test]
    fn outside_and_in_a_room_it_looks_over_its_shoulder_and_through_a_door_with_its_eye() {
        let told = Told { people: true, things: true, ways: true, sounds: true };
        // Steps under the sky, in rooms, and doors gone through; and how many of each were seen by the eye. Without foes: a fight is seen by the eye.
        let (mut outside, mut inside, mut doors) = ((0, 0), (0, 0), (0, 0));
        for seed in [14, 15, 16] {
            let config = BattleConfig { official_screen: true, bots: 1, ..BattleConfig::official_like() };
            let mut game = Battle::new(seed, config);
            let mut player = Survivor { views: 4, ..Survivor::of(&config) };
            // Whoever comes down in a room went through no door.
            let (mut frame, mut audio, mut known, mut in_room) = (game.frame(), Vec::new(), 0, true);
            while !game.over() && game.step < 5400 {
                let since = game.step;
                let heard = game.mixer.heard.len();
                let shown = player.turn_of(&mut game, &mut super::super::senses::Numb, &frame, &audio, known, told, false).unwrap();
                (frame, audio, known) = (shown.frame, shown.audio, heard);
                if game.aloft().is_some() || game.drives.is_some() || game.map_open {
                    continue;
                }
                let me = game.player();
                let room = game.room_of([me.x, me.y + 0.2, me.z]).is_some();
                // Doors of houses it wanted into: right after the landing it may step into one before it has seen the map.
                let through = room && !in_room && player.house_m.is_some();
                let (count, by) = if through { (&mut doors, 1) } else { (if room { &mut inside } else { &mut outside }, (game.step - since) as u32) };
                (count.0, count.1) = (count.0 + by, count.1 + if game.third { 0 } else { by });
                in_room = room;
            }
        }
        println!("outside {outside:?}, inside {inside:?}, doors {doors:?}");
        assert!(doors.0 >= 6 && doors.1 * 10 >= doors.0 * 8, "through {} doors, {} with the eye", doors.0, doors.1);
        // In these first three minutes it goes from house to house: much of the time under the sky is near a door.
        assert!(outside.1 * 3 < outside.0 && inside.1 * 3 < inside.0, "by the eye: outside {outside:?}, inside {inside:?}");
    }

    #[test]
    fn a_look_aside_in_a_run_shows_the_side_and_the_feet_go_on() {
        let mut game = Battle::new(14, BattleConfig { bots: 1, real: true, ..BattleConfig::default() });
        game.lays_bare();
        game.set_down(400.0, 400.0, 0.0);
        let mut player = Survivor { peeks: true, on_the_way: true, now: 900, ..Survivor::default() };
        let signs = Signs { mag: Some(30), ..Signs::default() };
        let run = || vec![StepInput { repeat: Repeat(40), ..StepInput::hold(&["w", "LeftShift"], 1) }];
        let mut act = run();
        player.peeks_from_a_run(&signs, &mut act);
        assert_eq!(act.iter().map(|s| s.repeat.0).sum::<u32>(), 40);
        // Somebody to its right, whom it does not see before itself.
        let (x, y, z) = (game.player().x, game.player().y, game.player().z);
        let him = &mut game.fighters[1];
        (him.x, him.y, him.z, him.stance, him.armed) = (x + 25.0, y, z + 10.0, 0, false);
        assert!(super::super::senses::people_shown(&game).is_empty());
        game.act(&act).unwrap();
        let seen = super::super::senses::people_shown(&game);
        assert_eq!(seen.len(), 1, "looked {} aside", game.looks_aside);
        let me = game.player();
        assert!(me.z - z > 7.0 && (me.x - x).abs() < 0.2 && me.yaw.abs() < 1e-3, "the body ran on: {} {} {}", me.x - x, me.z - z, me.yaw);
        // The compass stays with the body, the ears go with the eyes, and it turns to him.
        let aside = player.peeked.unwrap();
        assert!((heads(&act).last().unwrap() - aside).abs() < 1e-3);
        assert!((aside - game.looks_aside).abs() < 0.01);
        let (right, up) = super::super::senses::turn_by(seen[0].x, seen[0].y, 0.0, game.focal());
        let look = Look { sights: vec![super::super::senses::Sight { kind: SightKind::Person, right, up }], ..Look::default() };
        let act = player.after_a_peek(aside, &signs, &look).unwrap();
        game.act(&act).unwrap();
        let (me, him) = (game.player(), &game.fighters[1]);
        assert!(turn_between(me.yaw, (him.x - me.x).atan2(him.z - me.z)).abs() < 0.15);
        // Not twice at once, and then to the other side.
        let mut act = run();
        (player.peeked, player.on_the_way) = (None, true);
        player.peeks_from_a_run(&signs, &mut act);
        assert_eq!(act.len(), 1);
        player.now += 90;
        player.peeks_from_a_run(&signs, &mut act);
        assert!(player.peeked.unwrap() < 0.0);
    }

    #[test]
    fn with_somebody_near_it_goes_so_that_he_does_not_hear_it() {
        let steps = |hushes: bool| {
            let mut game = Battle::new(14, BattleConfig { bots: 1, real: true, ..BattleConfig::default() });
            game.lays_bare();
            game.set_down(400.0, 400.0, 0.0);
            let mut player = Survivor { hushes, on_the_way: true, now: 900, ..Survivor::default() };
            player.sounds.add(&Noise::known(NoiseKind::Steps, 1.0, 35.0), 0.0, 890);
            let mut act = vec![StepInput { repeat: Repeat(30), ..StepInput::hold(&["w", "LeftShift"], 1) }];
            if hushes {
                player.goes_softly(&Signs { mag: Some(30), ..Signs::default() }, &mut act);
                assert_eq!(player.hushed, 1);
            }
            game.act(&act).unwrap();
            assert_eq!(game.player().stance, 0, "it stands again");
            game.mixer.heard.iter().filter(|h| h.own).map(|h| h.kind).collect::<Vec<_>>()
        };
        assert!(steps(false).contains(&super::super::SoundKind::Run));
        let soft = steps(true);
        assert!(!soft.is_empty() && !soft.contains(&super::super::SoundKind::Run), "{soft:?}");
    }

    #[test]
    fn a_trunk_is_told_from_a_wall_and_from_open_ground() {
        let open = vec![10.0f32; WAYS];
        assert!(stands_alone(&open, 0.0, way_at).is_none());
        let mut trunk = open.clone();
        trunk[15..18].fill(5.0);
        let (way, metres) = stands_alone(&trunk, 0.0, way_at).unwrap();
        assert!(way.abs() < 0.06 && metres == 5.0, "{way} {metres}");
        // Not where he does not come from, and no wall over the whole picture.
        assert!(stands_alone(&trunk, 0.6, way_at).is_none());
        assert!(stands_alone(&vec![5.0; WAYS], 0.0, way_at).is_none());
    }

    #[test]
    fn a_throw_lands_where_it_was_meant_to() {
        for real in [false, true] {
            let mut game = Battle::new(5, BattleConfig { bots: 1, real, ..BattleConfig::default() });
            game.set_down(400.0, 300.0, 0.0);
            game.lays_bare();
            for metres in [10.0f32, 15.0, 20.0, 25.0, 30.0, 40.0] {
                let Some(up) = throws_at(metres, real) else { assert!(!real && metres > 31.0); continue };
                let at = game.flies_to(0, super::super::world::LootKind::Grenade, 0.0, up);
                assert!((at[2] - 300.0 - metres).abs() < 1.6, "{metres} m, real {real}: {}", at[2] - 300.0);
            }
            assert!(throws_at(60.0, real).is_none());
        }
    }

    #[test]
    fn the_kind_asked_for_is_the_kind_in_the_hand() {
        for has in 1..8u32 {
            let holds = [has & 1 > 0, has & 2 > 0, has & 4 > 0];
            for (i, key) in ["5", "6", "8"].into_iter().enumerate().filter(|(i, _)| holds[*i]) {
                let mut game = Battle::new(5, BattleConfig { bots: 1, throwables: true, ..BattleConfig::official_like() });
                game.air = None;
                let me = &mut game.fighters[0];
                (me.grenades, me.smokes, me.stuns) = (holds[0].into(), holds[1].into(), holds[2].into());
                let presses = Survivor { holds, ..Survivor::default() }.presses_for(key);
                for _ in 0..presses {
                    game.act(&press("5", 3)).unwrap();
                }
                assert_eq!(game.to_throw, Some([super::super::world::LootKind::Grenade, super::super::world::LootKind::Smoke, super::super::world::LootKind::Stun][i]), "{holds:?} {key}");
            }
        }
    }

    #[test]
    fn hurt_by_somebody_unseen_it_first_leaves_his_line() {
        let signs = Signs { heading: Some(1.0), health: 60.0, mag: Some(30), spare: 90, hurt: true, ..Signs::default() };
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let shot = Noise { kind: NoiseKind::Shot, metres: 60.0, up: 0.0, sure: 1.0, chances: std::array::from_fn(|i| if i == 0 { 0.0 } else { -9.0 }), tone: [0.0; super::super::hearing::TONES], on: [0.0; 12], within: 0.0 };
        for (covers, runs) in [(false, false), (true, true)] {
            let mut player = Survivor { now: 500, covers, ..Survivor::default() };
            heard(&mut player, shot, 1.0);
            let act = player.decide(&blank, &signs, &Look::default());
            check_act(&act).unwrap();
            assert_eq!(act.iter().any(|s| s.has("LeftShift")), runs, "covers {covers}: {act:?}");
        }
    }

    fn heard(player: &mut Survivor, noise: Noise, yaw: f32) {
        player.now += 20;
        let now = player.now;
        player.sounds.add(&noise, yaw, now);
    }

    fn turned(act: &[StepInput]) -> f32 {
        act.iter().map(|s| s.dx).sum::<i32>() as f32 * RAD_PER_COUNT
    }

    #[test]
    fn a_sound_that_may_be_before_or_behind_is_listened_to_again_from_another_side() {
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let mirrored = |right: f32| {
            let (a, b) = (Noise::known(NoiseKind::Shot, right, 60.0), Noise::known(NoiseKind::Shot, PI - right, 60.0));
            Noise { chances: std::array::from_fn(|i| (a.chances[i].exp() + b.chances[i].exp() + 1e-4).ln()), ..a }
        };
        // He stands behind, a little to the right, or as far before it: a still head cannot tell, so one of the two is not where it looks first.
        let mut looks = Vec::new();
        for truth in [2.7f32, PI - 2.7] {
            let (mut player, mut yaw, mut turns) = (Survivor::default(), 0.0f32, 0);
            loop {
                heard(&mut player, mirrored(turn_between(yaw, truth)), yaw);
                let signs = Signs { heading: Some(yaw), health: 100.0, mag: Some(30), spare: 30, ..Signs::default() };
                let act = player.decide(&blank, &signs, &Look::default());
                check_act(&act).unwrap();
                yaw += turned(&act);
                turns += 1;
                if turn_between(yaw, truth).abs() < 0.35 {
                    looks.push(turns);
                    break;
                }
                assert!(turns < 6, "it looks to {yaw}, the shooter is at {truth}");
            }
            }
        assert!(looks.iter().any(|t| *t >= 2) && looks.iter().sum::<u32>() <= 6, "{looks:?}");
    }

    #[test]
    fn it_runs_from_a_pin_and_towards_somebody_who_loads() {
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let signs = Signs { heading: Some(0.0), health: 100.0, mag: Some(30), spare: 30, ..Signs::default() };
        let mut player = Survivor::default();
        heard(&mut player, Noise::known(NoiseKind::Pin, 0.4, 8.0), 0.0);
        let act = player.decide(&blank, &signs, &Look::default());
        assert!(turn_between(turned(&act), 0.4 + PI).abs() < 0.2 && act.last().unwrap().has("w"));
        let mut player = Survivor { now: 500, ..Survivor::default() };
        heard(&mut player, Noise::known(NoiseKind::Reload, 0.1, 18.0), 0.0);
        let act = player.decide(&blank, &signs, &Look::default());
        assert!(turned(&act).abs() < 0.3 && act.last().unwrap().has("w"));
    }

    #[test]
    fn with_eyes_for_the_ways_it_looks_before_it_runs_also_after_the_map() {
        let mut game = Battle::new(2, BattleConfig::default());
        game.map_open = true;
        let open = game.frame();
        let signs = read_signs(&open);
        let mut player = Survivor::default();
        let scene = Look { sights: Vec::new(), ways: vec![9.0; WAYS], ..Look::default() };
        player.decide(&open, &Signs { map_open: false, ..signs }, &scene);
        player.decide(&open, &signs, &Look::default());
        assert!(player.meant == 0.0 && player.want.is_some(), "it ran with closed eyes");
        let mut blind = Survivor::default();
        blind.decide(&open, &signs, &Look::default());
        assert!(blind.meant > 0.0);
    }

    #[test]
    fn far_from_the_next_zone_it_still_goes_into_a_house_for_a_rifle() {
        // Seed 940102: a house 30 m away and thirteen rifles about, but 162 runs past them.
        let all = Told { people: true, things: true, ways: true, sounds: true };
        let mut game = Battle::new(940_102, BattleConfig { bots_play: Level::Low, ..BattleConfig::default() });
        play_on(&mut game, &mut Survivor::default(), &mut Numb, 30 * 90, all, false).unwrap();
        assert!(game.truth().picked_up > 0, "{:?}", game.truth());
    }

    #[test]
    fn shut_in_a_house_it_finds_the_door_from_the_middle_of_the_room() {
        // Seed 930113: from corner to corner for ninety seconds, looking at the wall towards the zone, until the zone killed it.
        let all = Told { people: true, things: true, ways: true, sounds: true };
        let mut game = Battle::new(930_113, BattleConfig { bots_play: Level::Middle, floors: false, ..BattleConfig::default() });
        play_on(&mut game, &mut Survivor::default(), &mut Numb, 7_000, all, false).unwrap();
        // What it meets on this seed changes with every rule; that a room holds it until the zone kills it must not come back.
        assert!(game.truth().outside_zone_s < 60.0 && game.truth().died_of != Some(super::super::DeathCause::Zone), "{:?}", game.truth());
    }

    #[test]
    fn a_number_it_cannot_read_takes_no_rifle_away() {
        let mut player = Survivor::default();
        let mut says = |mag: Option<u32>, spare: u32| {
            let mut signs = Signs { mag, spare, ..Signs::default() };
            player.keeps_its_rifle(&mut signs);
            (signs.mag, signs.spare)
        };
        assert_eq!(says(None, 0), (None, 0), "nothing was ever read");
        assert_eq!(says(Some(4), 0), (Some(4), 0));
        assert_eq!(says(None, 0), (None, 0), "read once: a pattern on the ground");
        says(Some(30), 60);
        says(Some(28), 60);
        assert_eq!(says(None, 0), (Some(28), 60), "the number is hidden, the rifle is there");
        assert_eq!(says(Some(12), 30), (Some(12), 30));
        // It fired nine steps and loaded in the dark.
        player.remembers_the_rifle_in(&[StepInput { buttons: vec!["0".into()], repeat: Repeat(9), ..Default::default() }]);
        let mut signs = Signs::default();
        player.keeps_its_rifle(&mut signs);
        assert_eq!(signs.mag, Some(9));
        player.remembers_the_rifle_in(&press("r", 74));
        signs.mag = None;
        player.keeps_its_rifle(&mut signs);
        assert_eq!(signs.mag, Some(30));
    }

    #[test]
    fn it_loads_while_it_runs_to_the_zone() {
        // Late for the zone, the rifle empty, rounds beside it: it runs, and the rifle is full when it gets there.
        let mut game = Battle::new(14, BattleConfig { bots: 1, real: true, ..BattleConfig::default() });
        game.lays_bare();
        game.set_down(400.0, 400.0, 0.0);
        let me = &mut game.fighters[0];
        (me.armed, me.mag, me.spare) = (true, 0, 90);
        let mut player = Survivor { hurry: true, want: Some(0.0), ..Survivor::default() };
        let (z, frame) = (game.player().z, game.frame());
        for _ in 0..12 {
            let signs = Signs { heading: Some(0.0), health: 100.0, health_read: true, mag: Some(game.player().mag), spare: game.player().spare, ..Signs::default() };
            player.want = Some(0.0);
            let act = player.decide(&frame, &signs, &Look::default());
            assert!(act.iter().any(|s| s.has("w")), "it runs: {act:?}");
            game.act(&act).unwrap();
        }
        assert!(game.player().mag > 0 && game.player().z - z > 20.0, "{} rounds after {} m", game.player().mag, game.player().z - z);
        assert!(game.truth().empty_s < 6.0, "{}", game.truth().empty_s);
        // Not while a burst goes, with a full rifle, or with nothing beside it.
        let runs = || vec![StepInput { repeat: Repeat(20), ..StepInput::hold(&["w", "LeftShift"], 1) }];
        for (mag, spare) in [(30, 90), (11, 90), (0, 0)] {
            let mut act = runs();
            loads_as_it_goes(&Signs { mag: Some(mag), spare, ..Signs::default() }, &mut act);
            assert!(!act.iter().any(|s| s.has("r")));
        }
        let mut act = runs();
        loads_as_it_goes(&Signs { mag: Some(0), spare: 90, ..Signs::default() }, &mut act);
        assert_eq!((act.len(), act.iter().map(|s| s.repeat.0).sum::<u32>(), act[0].has("r"), act[1].has("r")), (2, 20, true, false));
        // Beside a turn as well, and the head goes as far as it would have gone; not in the step after Alt.
        let mut act = turn(1.0, &[]);
        let far = |act: &[StepInput]| act.iter().map(|s| s.dx * s.repeat.0 as i32).sum::<i32>();
        let before = far(&act);
        loads_as_it_goes(&Signs { mag: Some(0), spare: 90, ..Signs::default() }, &mut act);
        assert!(act[0].has("r") && far(&act) == before);
        let mut act = vec![StepInput::hold(&["LeftAlt"], 3), StepInput::wait(4)];
        loads_as_it_goes(&Signs { mag: Some(0), spare: 90, ..Signs::default() }, &mut act);
        assert!(!act.iter().any(|s| s.has("r")));
    }

    #[test]
    fn it_knows_where_it_looks_when_the_compass_is_read_wrong() {
        let mut player = Survivor::default();
        let mut says = |read: Option<f32>, turned: f32| {
            player.went = vec![turned / 2.0, turned];
            let mut signs = Signs { heading: read.map(f32::to_radians), ..Signs::default() };
            player.keeps_its_heading(&mut signs);
            signs.heading.map(|h| h.to_degrees().round())
        };
        assert_eq!(says(None, 0.0), None, "nothing was ever read");
        assert_eq!(says(Some(181.0), 0.0), Some(181.0));
        // 219 before a cloud is 19 or nothing: it turned 38 degrees and knows it.
        assert_eq!(says(Some(19.0), 38f32.to_radians()), Some(219.0));
        assert_eq!(says(None, 0.0), Some(219.0));
        assert_eq!(says(None, -20f32.to_radians()), Some(199.0));
        // What the compass goes on saying is so: something turned it that was not its own doing.
        assert_eq!((says(Some(90.0), 0.0), says(Some(90.0), 0.0), says(Some(90.0), 0.0)), (Some(199.0), Some(199.0), Some(90.0)));
        // Three misread figures that differ from each other are not believed, nor two with an unread one between them and another.
        assert_eq!((says(Some(19.0), 0.0), says(Some(290.0), 0.0), says(Some(9.0), 0.0)), (Some(90.0), Some(90.0), Some(90.0)));
        assert_eq!((says(Some(19.0), 0.0), says(None, 0.0), says(Some(19.0), 0.0), says(Some(19.0), 0.0)), (Some(90.0), Some(90.0), Some(90.0), Some(90.0)));
    }

    const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };

    /// By the closer look, at `at`, with the map it has read by then: plays for so many seconds or until `done`.
    fn plays_from(game: &mut Battle, at: [f32; 3], yaw: f32, seconds: u64, done: &dyn Fn(&Battle) -> bool) -> Survivor {
        game.air = None;
        let mut player = Survivor::of(&game.config);
        // It has read the map somewhere near by: its own mark hides the house it stands in.
        let away = (1..60).map(|k| [at[0] + 25.0 + k as f32, at[2] + (k % 7) as f32 * 3.0]).find(|p| game.free(p[0], p[1])).expect("room");
        game.set_down(away[0], away[1], yaw);
        game.fighters[0].health = 100.0;
        while player.place_was.is_none() {
            let until = game.step + 1;
            play_on(game, &mut player, &mut Numb, until, ALL, false).unwrap();
        }
        game.set_down(at[0], at[2], yaw);
        game.fighters[0].y = at[1];
        (player.want, player.ran, player.legs) = (None, None, 0);
        // Set down in a house it knows as much as if it had walked in.
        player.entered = game.room_of([at[0], at[1] + 0.3, at[2]]).is_some();
        game.map_open = false;
        let end = game.step + 30 * seconds;
        while game.step < end && !done(game) {
            let until = game.step + 1;
            play_on(game, &mut player, &mut Numb, until, ALL, false).unwrap();
        }
        player
    }

    #[test]
    fn it_gets_into_a_house_whose_doors_are_shut() {
        let config = BattleConfig { bots: 1, ..BattleConfig::official_close() };
        let island = Battle::new(12, config);
        let shut: Vec<usize> = (0..island.houses.len()).filter(|h| island.shut_sides(*h as u32).iter().filter(|s| s[0]).count() == 2 && island.houses[*h].openings.iter().any(|o| o.window)).step_by(17).take(10).collect();
        let ends: Vec<_> = shut.iter().map(|h| {
            let mut game = island.clone();
            let home = game.houses[*h].clone();
            let mid = [(home.lo[0] + home.hi[0]) / 2.0, (home.lo[1] + home.hi[1]) / 2.0];
            let at = (0..40).map(|k| (k as f32 * 0.7, 11.0)).map(|(a, r)| [mid[0] + a.sin() * r, mid[1] + a.cos() * r]).find(|p| game.free(p[0], p[1])).expect("room beside it");
            let inside = |b: &Battle| b.room_of([b.player().x, b.player().y + 0.3, b.player().z]).is_some();
            let y = game.land.height(at[0], at[1]);
            let player = plays_from(&mut game, [at[0], y, at[1]], (mid[0] - at[0]).atan2(mid[1] - at[1]), 45, &inside);
            (inside(&game), game.step, game.truth().doors_opened, game.truth().vaults, player.opened, player.leaps)
        }).collect();
        println!("{ends:?}");
        assert!(ends.iter().filter(|e| e.0).count() * 10 >= ends.len() * 8, "in, at step, doors, vaults, tried: {ends:?}");
        assert!(ends.iter().filter(|e| e.2 > 0).count() * 2 >= ends.len(), "few opened a door: {ends:?}");
    }

    #[test]
    fn late_for_the_zone_it_leaves_the_upper_floor_through_a_window() {
        let island = Battle::new(12, BattleConfig { bots: 1, ..BattleConfig::official_close() });
        let far: Vec<usize> = (0..island.houses.len()).filter(|h| island.houses[*h].storeys == 2 && island.next_zone.outside(island.houses[*h].lo[0], island.houses[*h].lo[1]) > 300.0).step_by(3).take(8).collect();
        let ends: Vec<_> = far.iter().map(|h| {
            let mut game = island.clone();
            // The zone shrinks already.
            (game.shrinking, game.phase_left) = (true, game.shrink_steps());
            let home = game.houses[*h].clone();
            let head = [(home.lo[0] + home.hi[0]) / 2.0, home.floor + super::super::rooms::STOREY, (home.lo[1] + home.hi[1]) / 2.0];
            let me = &mut game.fighters[0];
            (me.armed, me.mag, me.spare) = (true, 30, 90);
            let out = |b: &Battle| b.room_of([b.player().x, b.player().y + 0.3, b.player().z]).is_none() && b.player().lands.is_none() && b.player().y - b.land.height(b.player().x, b.player().z) < 0.1;
            plays_from(&mut game, head, 0.3, 40, &out);
            (out(&game), game.step, game.truth().drops, game.truth().vaults, game.player().health)
        }).collect();
        println!("{ends:?}");
        assert!(ends.iter().filter(|e| e.0).count() * 10 >= ends.len() * 7, "out, at step, drops, vaults, health: {ends:?}");
        assert!(ends.iter().filter(|e| e.2 > 0).count() * 2 >= ends.len(), "few came down by a window: {ends:?}");
    }

    #[test]
    fn an_open_doorway_is_farther_between_two_pieces_of_wall() {
        let at = |i: usize| (i as f32 - 15.5) * 0.05;
        let ways = |of: &dyn Fn(usize) -> f32| -> Vec<f32> { (0..WAYS).map(of).collect() };
        let one = doorways(&ways(&|i| if (10..14).contains(&i) { 10.0 } else { 5.0 }), at);
        assert!(one.len() == 1 && (one[0].0 - at(11) - 0.025).abs() < 0.01 && one[0].1 == 5.0, "{one:?}");
        // A corner of the room, the open country beside the corner of a house, and a wall that runs on out of the picture.
        for none in [ways(&|i| 8.0 - (i as f32 - 16.0).abs() * 0.3), ways(&|i| if i > 20 { 10.0 } else { 4.0 }), ways(&|_| 6.0)] {
            assert!(doorways(&none, at).is_empty(), "{none:?}");
        }
    }

    /// Someone beside a house he wants into, who knows nothing of its walls. Metres from its middle.
    fn beside_a_house(x: f32, z: f32) -> Survivor {
        let mut player = Survivor { vaults: true, fresh: true, wants_into: Some((500.0, 500.0)), ..Survivor::default() };
        player.place_was = Some((500.0 + x / player.cell_m(), 500.0 + z / player.cell_m()));
        player
    }

    #[test]
    fn it_looks_at_every_wall_of_a_house_from_far_enough_and_then_goes_on() {
        for blocked in [false, true] {
            for (x, z) in [(3.0f32, 9.0f32), (-9.0, -9.0), (16.0, 1.0)] {
                let mut player = beside_a_house(x, z);
                let (mut me, mut heading, mut faced, mut legs) = ([x, z], 0.7f32, [false; 4], 0);
                while let Some(act) = player.goes_round(heading) {
                    legs += 1;
                    assert!(legs < 12, "it never ends");
                    let first = act.iter().take_while(|s| !s.has("w")).map(|s| s.dx * s.repeat.0 as i32).sum::<i32>() as f32 * RAD_PER_COUNT;
                    let all = act.iter().map(|s| s.dx * s.repeat.0 as i32).sum::<i32>() as f32 * RAD_PER_COUNT;
                    let (way, was) = (heading + first, me);
                    // Something stands to the east of the house.
                    let to = [me[0] + way.sin() * player.meant, me[1] + way.cos() * player.meant];
                    if !(blocked && to[0] > 8.0 && to[0] > was[0]) {
                        me = to;
                    }
                    heading += all;
                    assert!((0..=8).all(|k| (was[0] + (me[0] - was[0]) * k as f32 / 8.0).hypot(was[1] + (me[1] - was[1]) * k as f32 / 8.0) > 7.0), "through the house: {was:?} {me:?}");
                    let side = (0..4).find(|k| me[0] * SIDES[*k][0] + me[1] * SIDES[*k][1] > 9.0 && (me[0] * SIDES[*k][1]).abs() + (me[1] * SIDES[*k][0]).abs() < 4.0);
                    if let Some(side) = side.filter(|_| turn_between(heading, (-me[0]).atan2(-me[1])).abs() < 0.5) {
                        faced[side] = true;
                    }
                    player.place_was = Some((500.0 + me[0] / player.cell_m(), 500.0 + me[1] / player.cell_m()));
                    player.fresh = true;
                }
                assert!(player.door_tries > GIVES_UP_AFTER, "the next house");
                assert!(faced.iter().filter(|f| **f).count() >= if blocked { 2 } else { 3 }, "blocked {blocked}, from {x},{z}: {faced:?}");
            }
        }
    }

    #[test]
    fn beside_a_house_without_a_rifle_it_runs_only_from_somebody_near() {
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let signs = Signs { heading: Some(0.0), health: 100.0, ..Signs::default() };
        for (house_m, up, hurt, runs) in [(Some(12.0), -0.04, false, false), (Some(12.0), -0.16, false, true), (Some(12.0), -0.04, true, true), (None, -0.04, false, true)] {
            let mut player = Survivor { vaults: true, house_m, now: 900, ..Survivor::default() };
            let look = Look { sights: vec![Sight { kind: SightKind::Person, right: 0.2, up }], ways: vec![9.0; WAYS], ..Look::default() };
            let act = player.decide(&blank, &Signs { hurt, ..signs.clone() }, &look);
            assert_eq!(act.iter().any(|s| s.has("w")), runs, "house {house_m:?}, up {up}, hurt {hurt}");
        }
    }

    #[test]
    fn whoever_is_through_a_door_has_room_before_him() {
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let signs = Signs { heading: Some(0.0), health: 100.0, ..Signs::default() };
        for (was_in, ahead) in [(false, 5.0), (false, 0.6), (true, 5.0), (true, 0.6)] {
            let mut player = Survivor { vaults: true, indoors: was_in, tried_way: Some(was_in), now: 900, ..Survivor::default() };
            player.decide(&blank, &signs, &Look { ways: vec![ahead; WAYS], ..Look::default() });
            assert_eq!((player.indoors, player.tried_way), (was_in != (ahead > 2.0), None), "was in {was_in}, {ahead} m before him");
        }
    }

    #[test]
    fn the_house_it_means_to_search_stays_the_one_it_goes_round() {
        let mut game = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::default() });
        (game.fighters[1].alive, game.map_open) = (false, true);
        let homes = game.houses.clone();
        let mid = |h: &super::super::rooms::House| ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
        // Between two houses, a little nearer to the one than to the other, and then the other way about.
        let (a, b, _) = homes.iter().flat_map(|a| homes.iter().map(move |b| (mid(a), mid(b)))).map(|(a, b)| (a, b, apart(a, b))).filter(|p| (14.0..30.0).contains(&p.2)).min_by(|p, q| p.2.total_cmp(&q.2)).expect("a village");
        let mut player = Survivor { vaults: true, now: 9000, ..Survivor::default() };
        let mut meant = Vec::new();
        for (part, forgets) in [(0.42f32, false), (0.58, false), (0.58, true)] {
            player.wants_house = player.wants_house.filter(|_| !forgets);
            let me = &mut game.fighters[0];
            (me.x, me.z, me.armed) = (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part, false);
            (game.next_zone.r, game.next_zone.x, game.next_zone.z) = (300.0, a.0, a.1);
            let frame = game.frame();
            (player.want, player.ran, player.search) = (None, None, 0);
            player.decide(&frame, &Signs { clock: Some((200, false)), ..read_signs(&frame) }, &Look::default());
            meant.push(player.wants_house.expect("a house"));
        }
        assert!(meant[0] == meant[1] && meant[2] != meant[1], "{meant:?}");
    }

    #[test]
    fn a_window_seen_after_a_run_is_remembered_where_it_is() {
        // The map told a place, then it ran five metres to the north without another look at the map, and sees a window two metres before it.
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let mut player = beside_a_house(0.0, -12.0);
        let mut act = Vec::new();
        player.run(&mut act, 0.0, 0.0, 5.0);
        let way = player.runs.expect("a run");
        let meant = player.meant;
        player.since = (player.since.0 + way.sin() * meant, player.since.1 + way.cos() * meant);
        let window = WayIn { right: 0.0, metres: 2.0, square: 0.0, window: true, wide: 1.2 };
        let at = player.on_the_map(&window, 0.0).expect("a place");
        let north = (at.1 - 500.0) * player.cell_m();
        assert!((north - (-12.0 + meant + 2.0)).abs() < 0.05, "{north}");
        // And by itself: whatever run it decides on is counted from the place of the map.
        let mut player = Survivor { vaults: true, now: 900, place_was: Some((500.0, 500.0)), ..Survivor::default() };
        let near = Look { sights: vec![Sight { kind: SightKind::Person, right: 0.2, up: -0.04 }], ways: vec![9.0; WAYS], ..Look::default() };
        player.decide(&blank, &Signs { heading: Some(0.0), health: 100.0, ..Signs::default() }, &near);
        assert!(player.meant > 0.0 && (player.since.0.hypot(player.since.1) - player.meant).abs() < 0.01, "{:?} {}", player.since, player.meant);
    }

    #[test]
    fn to_a_pattern_on_a_wall_it_goes_twice_and_never_again() {
        let mut player = beside_a_house(0.0, 14.0);
        let o = (500.0 + 6.0 / player.cell_m(), 500.0);
        player.openings = vec![(o, false, -PI / 2.0)];
        for walk in 0..3 {
            player.fresh = true;
            assert_eq!(player.goes_back_to_an_opening(0.0).is_some(), walk < 2, "walk {walk}");
        }
        assert!(player.openings.is_empty() && player.no_window.is_empty());
    }

    #[test]
    fn shut_in_it_takes_the_open_doorway_and_not_the_farthest_corner() {
        let room = || Survivor { vaults: true, indoors: true, want: Some(0.0), scan: Some(Scan { left: 5, for_door: true, best: None }), ..Survivor::default() };
        let mut player = room();
        let ways: Vec<f32> = (0..WAYS).map(|i| if (20..23).contains(&i) { 10.0 } else { 4.0 + (31 - i) as f32 * 0.16 }).collect();
        let act = player.go(0.0, 0.0, &ways);
        let right = act.iter().map(|s| s.dx * s.repeat.0 as i32).sum::<i32>() as f32 * RAD_PER_COUNT;
        assert!((right - way_at(21)).abs() < 0.06 && player.meant > 4.0 && player.got_out && player.scan.is_none(), "{right}");
        // Out there it is outside, whatever the map says; before it went through anything it is not.
        let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        let signs = Signs { heading: Some(1.0), health: 100.0, ..Signs::default() };
        for got_out in [true, false] {
            let mut player = Survivor { got_out, boxed: 2, ..room() };
            player.decide(&blank, &signs, &Look { ways: vec![10.0; WAYS], ..Look::default() });
            assert_eq!(player.indoors, !got_out);
        }
    }

    #[test]
    fn without_a_door_in_sight_it_leaves_by_the_window_after_a_while() {
        for (shut_for, leaps) in [(0, 0), (3, 1)] {
            let mut player = Survivor { vaults: true, indoors: true, shut_for, holes: vec![WayIn { window: true, right: 0.1, metres: 3.0, square: 0.1, wide: 1.9 }], ..Survivor::default() };
            // Open towards where it wants to go: from corner to corner of the room.
            player.go(0.0, 0.0, &[7.0; WAYS]);
            assert_eq!(player.leaps, leaps, "shut in for {shut_for}");
        }
    }

    #[test]
    fn it_leaves_a_room_through_its_door() {
        // Walls at 2 m all round but for one opening behind it.
        let mut player = Survivor { want: Some(0.0), ..Survivor::default() };
        let mut heading = 0.0f32;
        for _ in 0..12 {
            let open = |way: f32| if turn_between(way, 2.6).abs() < 0.25 { 9.0 } else { 2.0 };
            let ways: Vec<f32> = (0..WAYS).map(|i| open(heading + way_at(i))).collect();
            let act = player.go(heading, 0.0, &ways);
            heading += act.iter().map(|s| s.dx).sum::<i32>() as f32 * RAD_PER_COUNT;
            if player.meant > 0.0 {
                assert!(turn_between(heading, 2.6).abs() < 0.3, "ran at a wall: {heading}");
                return;
            }
        }
        panic!("it never ran");
    }
}
