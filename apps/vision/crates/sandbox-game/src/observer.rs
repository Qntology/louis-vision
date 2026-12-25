//! `observation_only` agent for the 13-rung ladder.
//!
//! Unlike [`crate::baseline`], this agent never reads the oracle. Its only inputs are
//! [`GameState::observation`] (blocks and mobs within the view radius, player,
//! inventory) and the accept/reject result of its own actions; it learns the edge of
//! the world from `out_of_bounds` rejections and keeps its own map of what it has seen.
//!
//! The game accepts a move of any length, which would let an agent jump anywhere. The
//! agent does not use that: every move ends on a column it has seen, at most one view
//! radius away. It reads structured observations, not pixels, so it is not
//! `vision_only`, and its result is NOT an official CUA-bench score.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::action::{GameAction, GameError};
use crate::observation::{GameObservation, VisibleBlock, VisibleMob};
use crate::registry::*;
use crate::fps::{crosshair, crosshairs, far_blocks, read_view, render, render_from, Hit, Light, Pose, Seen};
use crate::learned_view::LookReader;
use crate::slips::{draw, say, Truth};
use crate::stereo_view::{read_known, read_stereo, spot_mobs, StereoReader, BASELINE_M};
use crate::state::{GameState, HostileMob, VIEW_RADIUS_BLOCKS};

type Cell = (i32, i32);

/// How the agent sees the world around it. Position and inventory (the HUD) are read as
/// text in every mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Eyes {
    /// The structured list of visible blocks and mobs.
    Structured,
    /// First-person camera frames in four directions, and clicks through the crosshair.
    FirstPerson(Light),
}

/// Distances for fighting in real time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tactics {
    /// Step back when a mob is closer than this (metres).
    pub retreat_below: f32,
    /// A place to step back to must be at least this far from every mob in view.
    pub room: f32,
    /// Rest away from mobs when health falls below this.
    pub rest_below: f32,
    /// Step back to a merely better place when there is no clear one.
    pub partial_retreat: bool,
    /// After stepping back, look only at the pursuers.
    pub look_behind: bool,
    /// Stay on the mob that was hit last.
    pub focus: bool,
    /// Stop waiting for mobs that do not come, and stop hitting ones that are not there.
    pub give_up: bool,
    /// Measure distances with a second picture from one step aside (SGBM) instead of
    /// assuming flat ground. Takes longer to look.
    pub stereo: bool,
    /// With `stereo`: take the second picture only where the ground is not known yet.
    pub recall: bool,
    /// Do not believe in placed kinds of blocks the player has not placed.
    pub natural_only: bool,
    /// Run from several mobs at once until the player has a stone pickaxe.
    pub flee: bool,
    /// Do a step again when it went wrong, from what the player has by then, instead of
    /// ending the run at the first misread column or lost station.
    pub persist: bool,
    /// Remember mobs that are out of view and move them to where they must be by now.
    pub track: bool,
    /// Move the head as a player does: turning takes as long as the angle needs, a picture in
    /// the direction already faced costs nothing, and the way somewhere is used to look
    /// around.
    pub rove: bool,
    /// Choose where to walk by where the mobs will be on arrival, not by where they are now:
    /// step back to open ground, and do not walk into a group on the way to something.
    pub wary: bool,
    /// Keep a cool head when hit: no look all around when it is plain who did it, away from
    /// the place when it is not; hands free before a mob arrives; few aims for a blow and none
    /// at a place where three have met nothing; let go of the pickaxe when something hits or
    /// the block takes longer than it should.
    pub alert: bool,
    /// Diagnosis only: be told what stands around instead of seeing it. Shows whether a
    /// failure comes from the eyes or from the hands; never a score.
    pub told: bool,
    /// Diagnosis only: be told about mobs, or about blocks, and see the rest.
    pub told_mobs: bool,
    pub told_blocks: bool,
    /// Diagnosis only: with `told`, only what the pictures really show: inside the field of
    /// view and not hidden behind anything.
    pub in_view: bool,
    /// Diagnosis only: with `told` and `in_view`, go wrong as often, and in the same ways, as
    /// the learned reader does on looks it was not trained on (1.0; 2.0: twice as often, 0.0:
    /// off). Plays hundreds of games in minutes without a graphics card, to try tactics on;
    /// never a score.
    pub slips: f32,
    /// Diagnosis only: with `told`, the tenths of a second every reading takes.
    pub think: u64,
    /// Diagnosis only: print what a learned reader read next to what was there.
    pub trace: bool,
}

impl Default for Tactics {
    fn default() -> Self {
        Tactics { retreat_below: 2.6, room: 5.0, rest_below: 0.0, partial_retreat: false, look_behind: false, focus: false, give_up: false, stereo: false, recall: false, natural_only: false, flee: false, persist: false, track: false, rove: false, wary: false, alert: false, told: false, told_mobs: false, told_blocks: false, in_view: false, slips: 0.0, think: 0, trace: false }
    }
}

/// Why a run ended before the last rung.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "stop", rename_all = "snake_case")]
pub enum Stop {
    Budget,
    Died,
    /// Everything reachable has been seen and the block or mob is not there.
    NotFound { what: String },
    Rejected { action: String, code: String },
}

#[derive(Clone, Debug, Serialize)]
pub struct ObserverReport {
    pub actions: u32,
    pub moves: u32,
    pub rejected: u32,
    pub cells_seen: usize,
    pub stop: Option<Stop>,
}

/// A mob, where it is now as far as the agent can tell.
#[derive(Clone, Copy, Debug)]
struct Track {
    cell: Cell,
    /// Up to when its movement has been worked out.
    moved: u64,
    /// When a picture last showed it.
    seen: u64,
}

/// From this distance (metres) a mob stays where it is and hits.
const MOB_REACH: f32 = 1.6;
/// Mobs walk straight at the player, one column every half second.
const STEP_TICKS: u64 = 5;
/// A column that stayed hidden in this many looks from close by is not worth another walk:
/// without this the agent paces between two places that both cannot show it.
const HIDDEN_LOOKS: u32 = 3;
/// A mob not seen for this long is forgotten.
const FORGET_TICKS: u64 = 60;

struct Agent<'a> {
    game: &'a mut GameState,
    /// Names the columns in the pictures instead of the rules in this crate.
    reader: Option<&'a mut dyn LookReader>,
    /// The columns the last look could make out (learned reader only). The others stay as
    /// they were: hidden is not empty.
    made_out: BTreeSet<Cell>,
    eyes: Eyes,
    frames: u64,
    /// Columns whose picture led to a refused action; not believed again.
    wrong: BTreeSet<Cell>,
    obs: GameObservation,
    /// Every column seen so far and what stood on it last time.
    map: BTreeMap<Cell, Option<BlockId>>,
    mobs: BTreeMap<u32, Cell>,
    /// First coordinates known to be outside the world: (min x, max x, min z, max z).
    edge: (i32, i32, i32, i32),
    /// Box that is certainly inside the world.
    inside: (i32, i32, i32, i32),
    /// Box around the columns the player has stood on. `inside` also holds what was seen, and
    /// a misread picture can put something beyond the edge.
    been: (i32, i32, i32, i32),
    budget: u32,
    /// Real time: actions and looking around take game time, mobs hunt, and the run ends
    /// at this tick.
    deadline: Option<u64>,
    /// Set while fighting, so that retreating does not start another fight.
    fighting: bool,
    /// When the pictures being read were taken, one entry per picture.
    shot_ticks: Vec<u64>,
    /// Diagnosis: where the mobs were at those moments (only with `slips`).
    shot_mobs: Vec<Vec<HostileMob>>,
    /// When the picture that shows a column was taken; what stands still does not care, but a
    /// mob has walked on since.
    taken_at: BTreeMap<Cell, u64>,
    /// How often a column was within sight of a look around and still not made out.
    hidden: BTreeMap<Cell, u32>,
    /// Where the head points (only with `rove`).
    facing: f32,
    /// Mobs in view or remembered (only with `track`).
    tracks: Vec<Track>,
    /// Something hit the player and no picture showed it.
    struck: bool,
    /// A mob stood in front of what was aimed at.
    in_the_way: bool,
    /// Measured ground level of columns (stereo only).
    levels: BTreeMap<Cell, i32>,
    /// The pictures being taken now come in stereo pairs.
    measuring: bool,
    /// Moving without looking around on arrival.
    running: bool,
    tactics: Tactics,
    /// Mobs not worth attention until a tick: misread, or stuck behind something.
    ignored: BTreeMap<Cell, u64>,
    /// Blocks made out in the distance: where to look next, not something to rely on.
    hints: BTreeMap<Cell, BlockId>,
    /// The nearest mob's column, since when it has stood there. Mobs always come closer if
    /// they can, so one that stays put is stuck behind something.
    standing: Option<(Cell, u64)>,
    /// Health fell since the last look around: something is hitting from out of view.
    hurt: bool,
    last_look: u64,
    has_flint: bool,
    mob_done: bool,
    /// Iron ore (and coal to smelt it) still to be collected.
    ore_left: u32,
    /// Where the agent last put each station.
    stations: BTreeMap<BlockId, Cell>,
    report: ObserverReport,
}

fn dist2(a: Cell, b: Cell) -> i64 {
    let (dx, dz) = ((a.0 - b.0) as i64, (a.1 - b.1) as i64);
    dx * dx + dz * dz
}

const SIGHT: i32 = VIEW_RADIUS_BLOCKS;
/// How far away a block can still be made out as a hint.
const FAR_SIGHT_M: f32 = 18.0;

/// Stable key for a mob known only by where it stands.
fn mob_key(at: Cell) -> u32 {
    ((at.0 as u32 & 0xffff) << 16) | (at.1 as u32 & 0xffff)
}

impl<'a> Agent<'a> {
    fn new(game: &'a mut GameState, budget: u32, eyes: Eyes, reader: Option<&'a mut dyn LookReader>) -> Self {
        let obs = game.observation();
        let here = (obs.player.x.floor() as i32, obs.player.z.floor() as i32);
        let mut agent = Agent {
            game,
            reader,
            made_out: BTreeSet::new(),
            eyes,
            frames: 0,
            wrong: BTreeSet::new(),
            obs,
            map: BTreeMap::new(),
            mobs: BTreeMap::new(),
            edge: (i32::MIN, i32::MAX, i32::MIN, i32::MAX),
            inside: (here.0, here.0, here.1, here.1),
            been: (here.0, here.0, here.1, here.1),
            budget,
            deadline: None,
            fighting: false,
            shot_ticks: Vec::new(),
            shot_mobs: Vec::new(),
            taken_at: BTreeMap::new(),
            hidden: BTreeMap::new(),
            facing: 0.0,
            tracks: Vec::new(),
            struck: false,
            in_the_way: false,
            levels: BTreeMap::new(),
            measuring: false,
            running: false,
            tactics: Tactics::default(),
            ignored: BTreeMap::new(),
            hints: BTreeMap::new(),
            standing: None,
            hurt: false,
            last_look: 0,
            has_flint: false,
            mob_done: false,
            ore_left: 4,
            stations: BTreeMap::new(),
            report: ObserverReport { actions: 0, moves: 0, rejected: 0, cells_seen: 0, stop: None },
        };
        agent.remember();
        agent
    }

    fn alert(&self) -> bool {
        self.tactics.alert && self.live()
    }

    fn here(&self) -> Cell {
        (self.obs.player.x.floor() as i32, self.obs.player.z.floor() as i32)
    }

    fn include(&mut self, c: Cell) {
        let i = self.inside;
        self.inside = (i.0.min(c.0), i.1.max(c.0), i.2.min(c.1), i.3.max(c.1));
    }

    fn in_edge(&self, c: Cell) -> bool {
        c.0 > self.edge.0 && c.0 < self.edge.1 && c.1 > self.edge.2 && c.1 < self.edge.3
    }

    fn surely_inside(&self, c: Cell) -> bool {
        c.0 >= self.inside.0 && c.0 <= self.inside.1 && c.1 >= self.inside.2 && c.1 <= self.inside.3
    }

    /// Tenths of a second to turn the head to `yaw`: a quarter turn takes two.
    fn turn_ticks(&self, yaw: f32) -> u64 {
        let a = (yaw - self.facing).rem_euclid(std::f32::consts::TAU);
        let a = a.min(std::f32::consts::TAU - a);
        if a < 0.1 { 0 } else { (a / std::f32::consts::FRAC_PI_4 - 0.01).ceil() as u64 }
    }

    /// The four directions, nearest first, and when each picture is taken: ticks from the
    /// start of the look.
    fn round(&self) -> Vec<(f32, u64)> {
        let quarter = std::f32::consts::FRAC_PI_2;
        let first = (self.facing / quarter).round() * quarter;
        let start = self.turn_ticks(first);
        (0..4).map(|i| ((first + i as f32 * quarter).rem_euclid(std::f32::consts::TAU), start + 2 * i as u64)).collect()
    }

    /// Walk (if there is somewhere to go) and look around on the way, so that the last picture
    /// is taken on arrival; what does not fit is done standing.
    fn walk_and_look(&mut self, action: Option<&GameAction>) -> (Result<(), GameError>, Vec<(crate::render::GameFrame, Pose)>) {
        let Eyes::FirstPerson(light) = self.eyes else { return (Err(GameError::Unsupported { what: "no camera".into() }), Vec::new()) };
        let round = self.round();
        let length = round[3].1;
        let walk = action.map_or(0, |a| self.game.action_ticks(a));
        let start = walk.saturating_sub(length);
        let mut shots = Vec::new();
        let mut taken = Vec::new();
        let (mut mobs, slips) = (Vec::new(), self.tactics.slips > 0.0);
        let mut frames = self.frames;
        let mut shoot = |game: &GameState, now: u64| {
            for (yaw, at) in &round {
                if start + at == now {
                    frames += 1;
                    taken.push(game.tick);
                    if slips {
                        mobs.push(game.mobs.clone());
                    }
                    let pose = Pose { x: game.player.x, z: game.player.z, yaw: *yaw, pitch: -0.45 };
                    shots.push((render(game, &pose, &light, frames), pose));
                }
            }
        };
        shoot(self.game, 0);
        let mut result = Ok(());
        let mut now = 0;
        if let Some(action) = action {
            let before = self.game.tick;
            result = self.game.apply_live_watching(action, &mut |game, left| shoot(game, walk - left)).map(|_| ());
            now = self.game.tick - before;
        }
        // A refused walk took no time: the look is then done from here, standing.
        while now < start + length && self.game.player.alive && result.is_ok() {
            self.game.advance_live(1);
            now += 1;
            shoot(self.game, now);
        }
        self.frames = frames;
        self.shot_ticks = taken;
        self.shot_mobs = mobs;
        self.facing = round[3].0;
        (result, shots)
    }

    /// The current observation through the agent's eyes.
    fn look(&mut self) -> GameObservation {
        if self.tactics.rove && self.live() && self.eyes != Eyes::Structured {
            let shots = self.walk_and_look(None).1;
            return self.digest(shots);
        }
        // Four quarter turns; with stereo also a side step and back in each direction.
        self.measuring = self.tactics.stereo && !(self.tactics.recall && self.knows_ground(None));
        // The four side steps trace a small square: turn, step, turn, step, and the player is
        // back where it began. No step has to be undone.
        self.pass(if self.measuring { 12 } else { 8 });
        let obs = self.game.observation();
        let Eyes::FirstPerson(light) = self.eyes else { return obs };
        let (px, pz) = (obs.player.x, obs.player.z);
        let shots: Vec<_> = (0..4)
            .map(|i| {
                let corner = if self.measuring { [(0.0, 0.0), (0.0, BASELINE_M), (-BASELINE_M, BASELINE_M), (-BASELINE_M, 0.0)][i] } else { (0.0, 0.0) };
                let pose = Pose { x: px + corner.0, z: pz + corner.1, yaw: i as f32 * std::f32::consts::FRAC_PI_2, pitch: -0.45 };
                self.frames += 1;
                (render(self.game, &pose, &light, self.frames), pose)
            })
            .collect();
        self.shot_ticks = vec![self.game.tick; shots.len()];
        self.shot_mobs = vec![self.game.mobs.clone(); shots.len()];
        self.digest(shots)
    }

    /// What pictures taken around here say.
    fn digest(&mut self, shots: Vec<(crate::render::GameFrame, Pose)>) -> GameObservation {
        let mut obs = self.game.observation();
        let Eyes::FirstPerson(light) = self.eyes else { return obs };
        let (px, pz) = (obs.player.x, obs.player.z);
        obs.visible_blocks.clear();
        obs.visible_mobs.clear();
        if self.live() {
            for (cell, block) in far_blocks(&shots, SIGHT as f32, FAR_SIGHT_M) {
                if !self.map.contains_key(&cell) {
                    self.hints.insert(cell, block);
                }
            }
        }
        let named = self.read(&shots, &light);
        self.made_out = named.iter().map(|(cell, _)| *cell).collect();
        if self.reader.is_some() || self.tactics.in_view {
            let now = self.game.observation();
            (obs.tick, obs.player) = (now.tick, now.player);
        }
        for ((x, z), seen) in named {
            let distance_m = ((x as f32 + 0.5 - px).powi(2) + (z as f32 + 0.5 - pz).powi(2)).sqrt();
            if distance_m > SIGHT as f32 || self.wrong.contains(&(x, z)) {
                continue;
            }
            match seen {
                Some(Seen::Block(block)) => obs.visible_blocks.push(VisibleBlock { x, z, block, distance_m }),
                // A picture has no ids or health bars; the position names the mob.
                Some(Seen::Mob) => obs.visible_mobs.push(VisibleMob { id: mob_key((x, z)), kind: "seen".into(), x, z, hp: 0, distance_m }),
                None => {}
            }
        }
        obs
    }

    /// Whether most of the ground close by (or close to where the agent looks) is measured.
    fn knows_ground(&self, towards: Option<Cell>) -> bool {
        let (here, centre) = (self.here(), towards.unwrap_or(self.here()));
        let (mut known, mut all) = (0, 0);
        for dx in -5..=5 {
            for dz in -5..=5 {
                let c = (centre.0 + dx, centre.1 + dz);
                if dx * dx + dz * dz <= 25 && dist2(here, c) <= 49 && self.in_edge(c) {
                    all += 1;
                    known += usize::from(self.levels.contains_key(&c));
                }
            }
        }
        known * 10 >= all * 8
    }

    /// Name the columns around the player from pictures already taken.
    fn read(&mut self, shots: &[(crate::render::GameFrame, Pose)], light: &Light) -> Vec<(Cell, Option<Seen>)> {
        let mut out = self.read_any(shots, light);
        if self.tactics.told_mobs {
            out.retain(|(_, seen)| *seen != Some(Seen::Mob));
            let here = self.here();
            let mobs: Vec<Cell> = self.game.mobs.iter().map(|m| (m.x, m.z)).filter(|c| dist2(here, *c) <= 64).collect();
            out.retain(|(c, _)| !mobs.contains(c));
            out.extend(mobs.into_iter().map(|c| (c, Some(Seen::Mob))));
        }
        if self.tactics.told_blocks {
            let here = self.here();
            out.retain(|(_, seen)| *seen == Some(Seen::Mob));
            for (c, b) in self.game.blocks.iter().filter(|(c, _)| dist2(here, **c) <= 64) {
                out.push((*c, Some(Seen::Block(*b))));
            }
        }
        if self.tactics.natural_only {
            let placed = |b: &BlockId| matches!(b, BlockId::Cobblestone | BlockId::Planks | BlockId::CraftingTable | BlockId::Furnace | BlockId::Portal | BlockId::Bedrock | BlockId::Dirt);
            out.retain(|(cell, seen)| match seen {
                Some(Seen::Block(b)) if placed(b) => self.stations.get(b) == Some(cell),
                _ => true,
            });
        }
        out
    }

    fn read_any(&mut self, shots: &[(crate::render::GameFrame, Pose)], light: &Light) -> Vec<(Cell, Option<Seen>)> {
        if self.tactics.told && self.tactics.slips > 0.0 {
            return self.read_slipping(shots, light.seed);
        }
        if self.tactics.told {
            let here = self.here();
            self.pass(self.tactics.think);
            let mut all = Vec::new();
            for x in here.0 - SIGHT..=here.0 + SIGHT {
                for z in here.1 - SIGHT..=here.1 + SIGHT {
                    let mob = self.game.mobs.iter().any(|m| (m.x, m.z) == (x, z));
                    let seen = if mob { Some(Seen::Mob) } else { self.game.block_at(x, z).map(Seen::Block) };
                    if self.tactics.in_view && !self.shows(shots, (x, z)) {
                        continue;
                    }
                    self.levels.insert((x, z), self.game.height_at(x, z));
                    all.push(((x, z), seen));
                }
            }
            return all;
        }
        let own = self.own_level();
        if let Some(reader) = self.reader.as_deref_mut() {
            // Pictures from one place belong together; on the way there are several places.
            let place = |p: &Pose| (p.x.floor() as i32, p.z.floor() as i32);
            let (mut columns, mut ticks): (Vec<crate::stereo_view::StereoColumn>, u64) = (Vec::new(), 0);
            self.taken_at.clear();
            let mut first = 0;
            for group in shots.chunk_by(|a, b| place(&a.1) == place(&b.1)) {
                let at = place(&group[0].1);
                let ticks_of = self.shot_ticks.get(first..first + group.len()).map(<[u64]>::to_vec);
                first += group.len();
                let (some, wait) = reader.read(group);
                ticks = wait; // the earlier pictures were read on the way
                let level = self.game.height_at(at.0, at.1); // the height it showed there
                for c in some {
                    // The picture that points most nearly at the column is the one it was read from.
                    if let Some(ticks_of) = &ticks_of {
                        let off = |p: &Pose| ((c.cell.1 as f32 + 0.5 - p.z).atan2(c.cell.0 as f32 + 0.5 - p.x) - p.yaw).cos();
                        let i = (0..group.len()).max_by(|a, b| off(&group[*a].1).total_cmp(&off(&group[*b].1))).expect("a picture");
                        self.taken_at.insert(c.cell, ticks_of[i]);
                    }
                    columns.retain(|o| o.cell != c.cell); // the later picture counts
                    columns.push(crate::stereo_view::StereoColumn { level: c.level + level - own, ..c });
                }
            }
            // What the player has set up it knows without looking: a furnace is made of stone and looks like one.
            for column in columns.iter_mut().filter(|c| c.seen != Some(Seen::Mob)) {
                if let Some((block, _)) = self.stations.iter().find(|(_, at)| **at == column.cell) {
                    column.seen = Some(Seen::Block(*block));
                }
            }
            if self.tactics.trace {
                self.print_reading(&columns, shots.len());
                if let Some(dir) = std::env::var_os("TRACE_DIR") {
                    for (i, (frame, pose)) in shots.iter().enumerate() {
                        let name = format!("t{:05}_{i}_yaw{:.0}.ppm", self.game.tick, pose.yaw.to_degrees().rem_euclid(360.0));
                        let mut data = format!("P6 {} {} 255\n", frame.width, frame.height).into_bytes();
                        data.extend_from_slice(&frame.rgb);
                        let _ = std::fs::write(std::path::Path::new(&dir).join(name), data);
                    }
                }
            }
            self.pass(ticks); // the world does not wait for the answer
            for c in &columns {
                self.levels.insert(c.cell, own + c.level);
            }
            return columns.into_iter().map(|c| (c.cell, c.seen)).collect();
        }
        if !self.tactics.stereo {
            let named = read_view(shots, SIGHT as f32);
            if self.tactics.trace {
                self.print_look(named.iter().map(|(cell, seen)| (*cell, *seen, None)));
            }
            return named;
        }
        if !self.measuring {
            let here = self.here();
            let near: Vec<_> = self.levels.iter().filter(|(c, _)| **c != here && dist2(here, **c) <= (SIGHT * SIGHT) as i64).map(|(c, l)| (*c, l - own)).collect();
            let mut out = read_known(shots, &near);
            for (cell, level) in spot_mobs(shots, SIGHT as f32) {
                out.retain(|(c, _)| *c != cell);
                out.push((cell, Some(Seen::Mob)));
                self.levels.entry(cell).or_insert(own + level);
            }
            return out;
        }
        let pairs: Vec<_> = shots
            .iter()
            .map(|(left, pose)| {
                self.frames += 1;
                (left.clone(), render_from(self.game, pose, BASELINE_M, light, self.frames), *pose)
            })
            .collect();
        let columns = read_stereo(&pairs, SIGHT as f32 + if self.tactics.recall { 5.0 } else { 0.0 }, StereoReader::default()).unwrap_or_default();
        for c in &columns {
            self.levels.insert(c.cell, own + c.level);
        }
        columns.into_iter().map(|c| (c.cell, c.seen)).collect()
    }

    /// Pictures are read by a trained network (or as if by one).
    fn learned(&self) -> bool {
        self.reader.is_some() || self.tactics.slips > 0.0
    }

    /// Diagnosis: what the learned reader would say about these pictures, mistakes included.
    fn read_slipping(&mut self, shots: &[(crate::render::GameFrame, Pose)], seed: u64) -> Vec<(Cell, Option<Seen>)> {
        let place = |p: &Pose| (p.x.floor() as i32, p.z.floor() as i32);
        let own = self.own_level();
        let now = std::mem::take(&mut self.game.mobs);
        let mut columns: BTreeMap<Cell, Option<Seen>> = BTreeMap::new();
        self.taken_at.clear();
        let mut first = 0;
        for group in shots.chunk_by(|a, b| place(&a.1) == place(&b.1)) {
            let at = place(&group[0].1);
            let off = |p: &Pose, c: Cell| ((c.1 as f32 + 0.5 - p.z).atan2(c.0 as f32 + 0.5 - p.x) - p.yaw).cos();
            let mut beside = Vec::new();
            for (i, (_, pose)) in group.iter().enumerate() {
                self.game.mobs = self.shot_mobs.get(first + i).cloned().unwrap_or_default();
                let aim = crosshairs(self.game);
                for n in 0..19 * 19 {
                    let c = (at.0 + n % 19 - 9, at.1 + n / 19 - 9);
                    let distance = (c.0 as f32 + 0.5 - pose.x).hypot(c.1 as f32 + 0.5 - pose.z);
                    // The picture that points most nearly at the column counts.
                    if c == at || off(pose, c) < 0.643 || group.iter().any(|(_, p)| off(p, c) > off(pose, c)) {
                        continue;
                    }
                    let truth = if !self.shown(&aim, pose, c) {
                        Truth::Hidden
                    } else if self.game.mobs.iter().any(|m| (m.x, m.z) == c) {
                        Truth::Is(Seen::Mob)
                    } else {
                        self.game.block_at(c.0, c.1).map_or(Truth::Empty, |b| Truth::Is(Seen::Block(b)))
                    };
                    let code = match truth {
                        Truth::Hidden => 0,
                        Truth::Empty => 1,
                        Truth::Is(Seen::Mob) => 2,
                        Truth::Is(_) => 3,
                    };
                    // Half of the mistakes come back in the next picture from the same place.
                    let key = [seed, mob_key(c) as u64, mob_key(at) as u64, code];
                    let again = if draw(&key) < 0.5 { 0 } else { self.frames + i as u64 };
                    let u = |salt: u64| draw(&[key[0], key[1], key[2], key[3], again, salt]);
                    let said = say(truth, distance, u(1) / self.tactics.slips, u(2));
                    let ticks = self.shot_ticks.get(first + i).copied().unwrap_or(self.game.tick);
                    if said.mob_beside {
                        let k = (u(3) * 8.0) as i32;
                        let k = if k >= 4 { k + 1 } else { k };
                        beside.push(((c.0 + k % 3 - 1, c.1 + k / 3 - 1), ticks));
                    }
                    if let Some(seen) = said.column {
                        columns.insert(c, seen);
                        self.taken_at.insert(c, ticks);
                    }
                }
            }
            for (c, ticks) in beside {
                if c != at && self.game.block_at(c.0, c.1).is_none() {
                    columns.insert(c, Some(Seen::Mob));
                    self.taken_at.insert(c, ticks);
                }
            }
            first += group.len();
        }
        self.game.mobs = now;
        let columns: Vec<_> = columns.into_iter().map(|(cell, seen)| crate::stereo_view::StereoColumn { cell, seen, level: self.game.height_at(cell.0, cell.1) - own }).collect();
        if self.tactics.trace {
            self.print_reading(&columns, shots.len());
        }
        self.pass(self.tactics.think);
        for c in &columns {
            self.levels.insert(c.cell, own + c.level);
        }
        columns.into_iter().map(|c| (c.cell, c.seen)).collect()
    }

    /// Diagnosis: whether any of the pictures shows a column: its ground, or what stands on it.
    fn shows(&self, shots: &[(crate::render::GameFrame, Pose)], c: Cell) -> bool {
        let aim = crosshairs(self.game);
        shots.iter().any(|(_, pose)| self.shown(&aim, pose, c))
    }

    /// Diagnosis: [`Self::shows`] for one picture; `aim` is what a crosshair would hit then.
    fn shown(&self, aim: &impl Fn(&Pose) -> Option<Hit>, pose: &Pose, c: Cell) -> bool {
        let turn = ((c.1 as f32 + 0.5 - pose.z).atan2(c.0 as f32 + 0.5 - pose.x) - pose.yaw).rem_euclid(std::f32::consts::TAU);
        if turn.min(std::f32::consts::TAU - turn) > 0.85 {
            return false;
        }
        // Heights are measured from the ground the picture was taken on.
        let level = (self.game.height_at(c.0, c.1) - self.game.height_at(pose.x.floor() as i32, pose.z.floor() as i32)) as f32;
        let taken = self.game.block_at(c.0, c.1).is_some() || self.game.mobs.iter().any(|m| (m.x, m.z) == c);
        [0.98f32, 0.6, 0.2].iter().any(|y| {
            let y = if taken { level + y } else { level };
            match aim(&Pose::aim(pose.x, pose.z, (c.0 as f32 + 0.5, y, c.1 as f32 + 0.5))) {
                Some(Hit::Block(x, z) | Hit::Ground(x, z)) => (x, z) == c,
                Some(Hit::Mob(id)) => self.game.mobs.iter().any(|m| m.id == id && (m.x, m.z) == c),
                None => false,
            }
        })
    }

    /// Diagnosis: one look in numbers, as `right/all`. All are the columns within 5 m (mobs: 7 m) where
    /// something stands or was taken to stand, and for the ground every column with a level (blocks, right to one block).
    fn print_look(&self, columns: impl Iterator<Item = (Cell, Option<Seen>, Option<i32>)>) {
        let (here, own) = (self.here(), self.own_level());
        let (mut blocks, mut mobs, mut ground) = ((0, 0), (0, 0), (0, 0));
        for (cell, seen, level) in columns {
            let far = dist2(here, cell);
            let mob = self.game.mobs.iter().any(|m| (m.x, m.z) == cell);
            let block = self.game.block_at(cell.0, cell.1).map(Seen::Block);
            if far <= 49 && (mob || seen == Some(Seen::Mob)) {
                mobs = (mobs.0 + u32::from(mob && seen == Some(Seen::Mob)), mobs.1 + 1);
            } else if far <= 25 && (block.is_some() || seen.is_some()) {
                blocks = (blocks.0 + u32::from(block == seen), blocks.1 + 1);
            }
            if let (true, Some(level)) = (far <= 25, level) {
                ground = (ground.0 + u32::from(own + level == self.game.height_at(cell.0, cell.1)), ground.1 + 1);
            }
        }
        eprintln!("[PLAY LOOK] t{} blocks {}/{} mobs {}/{} ground {}/{}", self.game.tick, blocks.0, blocks.1, mobs.0, mobs.1, ground.0, ground.1);
    }

    /// Diagnosis: mobs within 7 m and blocks within 5 m, as they are and as they were read.
    fn print_reading(&self, columns: &[crate::stereo_view::StereoColumn], shots: usize) {
        self.print_look(columns.iter().map(|c| (c.cell, c.seen, Some(c.level))));
        let here = self.here();
        let near = |c: &Cell, m: i64| dist2(here, *c) <= m * m;
        let at = |c: &Cell| (c.0 - here.0, c.1 - here.1);
        let mobs: Vec<_> = self.game.mobs.iter().map(|m| (m.x, m.z)).filter(|c| near(c, 7)).map(|c| at(&c)).collect();
        let read: Vec<_> = columns.iter().filter(|c| c.seen == Some(Seen::Mob) && near(&c.cell, 7)).map(|c| at(&c.cell)).collect();
        let hidden: Vec<_> = mobs.iter().filter(|m| !columns.iter().any(|c| at(&c.cell) == **m)).collect();
        let wrong = columns.iter().filter(|c| near(&c.cell, 5)).filter(|c| match (c.seen, self.game.block_at(c.cell.0, c.cell.1)) {
            (Some(Seen::Block(a)), b) => Some(a) != b,
            (None, b) => b.is_some(),
            (Some(Seen::Mob), _) => false,
        });
        let wrong: Vec<_> = wrong.map(|c| (at(&c.cell), c.seen, self.game.block_at(c.cell.0, c.cell.1))).collect();
        eprintln!("t{} hp{:.0} shots{shots} mobs {mobs:?} read {read:?} not looked at {hidden:?} wrong {wrong:?}", self.game.tick, self.game.player.health);
    }

    /// The player's own height, read like the coordinates.
    fn own_level(&self) -> i32 {
        let here = self.here();
        self.game.height_at(here.0, here.1)
    }

    fn live(&self) -> bool {
        self.deadline.is_some()
    }

    /// Where a mob that stood at `from` must be after some half-second steps: it walks along
    /// the longer way first, around nothing, and stops next to the player.
    fn walked(&self, from: Cell, steps: u64) -> Cell {
        self.walked_to(from, steps, self.here(), (self.obs.player.x, self.obs.player.z))
    }

    /// [`Self::walked`] towards a player who stands on column `here`, at `player`.
    fn walked_to(&self, from: Cell, steps: u64, here: Cell, player: (f32, f32)) -> Cell {
        let mut at = from;
        for _ in 0..steps {
            if (at.0 as f32 + 0.5 - player.0).hypot(at.1 as f32 + 0.5 - player.1) <= MOB_REACH {
                break;
            }
            let (dx, dz) = (here.0 - at.0, here.1 - at.1);
            let (along_x, along_z) = ((at.0 + dx.signum(), at.1), (at.0, at.1 + dz.signum()));
            let order = if dx.abs() >= dz.abs() { [along_x, along_z] } else { [along_z, along_x] };
            let free = |c: &Cell| *c != at && *c != here && self.map.get(c).is_none_or(|b| b.is_none());
            match order.into_iter().find(free) {
                Some(to) => at = to,
                None => break,
            }
        }
        at
    }

    /// How far the nearest mob will be from the player on arrival at `to`, if all of them
    /// give chase meanwhile (metres; large when there is none).
    fn clearance(&self, to: Cell) -> f32 {
        let player = (to.0 as f32 + 0.5, to.1 as f32 + 0.5);
        let steps = (self.distance(to) / 0.43).ceil() as u64 / STEP_TICKS;
        self.obs.visible_mobs.iter().map(|m| self.walked_to((m.x, m.z), steps, to, player))
            .map(|c| (dist2(c, to) as f32).sqrt()).fold(99.0, f32::min)
    }

    /// Bring the remembered mobs up to date. `read`: the columns a new picture has settled,
    /// with the mobs in it already in `obs.visible_mobs`; none when only time went by.
    fn follow(&mut self, read: Option<&BTreeSet<Cell>>) {
        if !self.tactics.track || !self.live() {
            return;
        }
        let now = self.obs.tick;
        let mut tracks: Vec<Track> = Vec::new();
        if let Some(read) = read {
            tracks.extend(self.obs.visible_mobs.iter().map(|m| (m.x, m.z)).filter(|c| read.contains(c)).map(|cell| {
                let taken = self.taken_at.get(&cell).copied().unwrap_or(now).min(now);
                let steps = (now - taken) / STEP_TICKS;
                Track { cell: self.walked(cell, steps), moved: taken + steps * STEP_TICKS, seen: taken }
            }));
        }
        let fresh = tracks.clone();
        let mut taken = vec![false; fresh.len()];
        let mut old: Vec<Track> = self.tracks.iter().map(|t| {
            let steps = now.saturating_sub(t.moved) / STEP_TICKS;
            Track { cell: self.walked(t.cell, steps), moved: t.moved + steps * STEP_TICKS, seen: t.seen }
        }).collect();
        old.sort_by_key(|t| std::cmp::Reverse(t.seen));
        for t in old {
            if now.saturating_sub(t.seen) > FORGET_TICKS {
                continue;
            }
            // The same mob, seen a step away from where it was expected?
            if let Some(i) = (0..fresh.len()).filter(|i| !taken[*i] && dist2(fresh[*i].cell, t.cell) <= 5).min_by_key(|i| dist2(fresh[*i].cell, t.cell)) {
                taken[i] = true;
                continue;
            }
            // Looked there, and it is not there.
            if read.is_some_and(|r| r.contains(&t.cell)) || tracks.iter().any(|o| o.cell == t.cell) {
                continue;
            }
            tracks.push(t);
        }
        self.tracks = tracks;
        let (px, pz) = (self.obs.player.x, self.obs.player.z);
        self.obs.visible_mobs = self.tracks.iter().map(|t| VisibleMob {
            id: mob_key(t.cell), kind: "seen".into(), x: t.cell.0, z: t.cell.1, hp: 0,
            distance_m: ((t.cell.0 as f32 + 0.5 - px).powi(2) + (t.cell.1 as f32 + 0.5 - pz).powi(2)).sqrt(),
        }).filter(|m| m.distance_m <= SIGHT as f32 + 4.0).collect();
        let here = self.here();
        if self.tactics.trace && read.is_some() {
            let at = |c: Cell| (c.0 - here.0, c.1 - here.1);
            let near = |c: &Cell| dist2(here, *c) <= 36;
            eprintln!("t{now}   believes {:?}, truth {:?}", self.tracks.iter().map(|t| t.cell).filter(near).map(at).collect::<Vec<_>>(), self.game.mobs.iter().map(|m| (m.x, m.z)).filter(near).map(at).collect::<Vec<_>>());
        }
        self.mobs.retain(|_, c| dist2(here, *c) > ((SIGHT + 4) * (SIGHT + 4)) as i64);
        self.mobs.extend(self.tracks.iter().map(|t| (mob_key(t.cell), t.cell)));
    }

    /// Read the HUD without looking around.
    fn read_hud(&mut self) {
        let now = self.game.observation();
        self.hurt |= now.player.health < self.obs.player.health;
        self.obs.player = now.player;
        self.obs.tick = now.tick;
        self.obs.inventory = now.inventory;
        self.obs.equipped = now.equipped;
        self.follow(None);
    }

    /// One frame towards a column: cheaper than a full look around, and only the columns
    /// it shows are updated.
    fn glance(&mut self, at: Cell) {
        self.measuring = self.tactics.stereo && !(self.tactics.recall && self.knows_ground(Some(at)));
        let before = self.game.tick;
        if self.tactics.rove {
            let (px, pz) = (self.obs.player.x, self.obs.player.z);
            let mut yaw = Pose::aim(px, pz, (at.0 as f32 + 0.5, 1.0, at.1 as f32 + 0.5)).yaw;
            if self.learned() {
                yaw = (yaw / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
            }
            self.pass(self.turn_ticks(yaw));
            self.facing = yaw;
        } else {
            self.pass(if self.measuring { 3 } else { 2 });
        }
        self.read_hud();
        let Eyes::FirstPerson(light) = self.eyes else { return };
        let (px, pz) = (self.obs.player.x, self.obs.player.z);
        let mut pose = Pose { pitch: -0.45, ..Pose::aim(px, pz, (at.0 as f32 + 0.5, 1.0, at.1 as f32 + 0.5)) };
        if self.learned() {
            // It learned from pictures along the axes; the target is at most 45 degrees off.
            pose.yaw = (pose.yaw / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
        }
        self.frames += 1;
        self.shot_ticks = vec![self.game.tick];
        self.shot_mobs = vec![self.game.mobs.clone()];
        let shot = (render(self.game, &pose, &light, self.frames), pose);
        let named = self.read(&[shot], &light);
        if self.reader.is_some() || self.tactics.told {
            self.read_hud(); // time went by while the picture was read
        }
        let settled: BTreeSet<Cell> = named.iter().map(|(cell, _)| *cell).collect();
        for (cell, seen) in named {
            let distance_m = self.distance(cell);
            if distance_m > SIGHT as f32 || self.wrong.contains(&cell) {
                continue;
            }
            self.mobs.retain(|_, c| *c != cell);
            self.obs.visible_mobs.retain(|m| (m.x, m.z) != cell);
            if seen == Some(Seen::Mob) {
                self.mobs.insert(mob_key(cell), cell);
                self.obs.visible_mobs.push(VisibleMob { id: mob_key(cell), kind: "seen".into(), x: cell.0, z: cell.1, hp: 0, distance_m });
            }
            self.map.insert(cell, if let Some(Seen::Block(b)) = seen { Some(b) } else { None });
        }
        if self.tactics.rove && self.game.tick == before {
            // Even a picture straight ahead takes a moment; without this, waiting for a mob
            // to come would never let it.
            self.pass(1);
            self.read_hud();
        }
        self.follow(Some(&settled));
    }

    /// Somebody is known to stand close enough to have hit the player. Whoever it was has moved
    /// at most one column since it was worked out where it is.
    fn knows_who(&self) -> bool {
        self.obs.visible_mobs.iter().any(|m| self.distance((m.x, m.z)) <= MOB_REACH + 1.1)
    }

    /// The player lost health. If nobody is known to be close enough, look around.
    fn after_a_hit(&mut self) {
        if self.alert() && self.knows_who() {
            self.hurt = false;
            return;
        }
        self.remember();
        self.struck = self.alert() && !self.knows_who();
    }

    /// Mine, and let go when something hits, or when it takes longer than it should: then it
    /// is not the block it was taken for.
    fn dig(&mut self, action: &GameAction) -> Result<(), GameError> {
        let GameAction::MineBlock { x, z } = *action else { return self.game.apply_live(action).map(|_| ()) };
        let should = self.map.get(&(x, z)).copied().flatten().map_or(u64::MAX, |b| {
            let speed = self.obs.equipped.and_then(|i| i.tool()).filter(|t| t.tier >= b.spec().required_tier).map_or(1.0, |t| t.speed);
            (b.spec().hardness_ticks as f32 / speed).ceil() as u64
        });
        let (mut health, mut ticks) = (self.game.player.health, 0);
        self.game.apply_live_while(action, &mut |game, _| {
            let hit = game.player.health < health;
            health = game.player.health;
            ticks += 1;
            !hit && ticks <= should
        }).map(|_| ())
    }

    fn nearest_mob(&self) -> Option<(f32, Cell)> {
        let ignored = |c: &Cell| self.ignored.get(c).is_some_and(|until| *until > self.obs.tick);
        self.obs.visible_mobs.iter().map(|m| (m.x, m.z)).filter(|c| !ignored(c)).map(|c| (self.distance(c), c)).min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// A mob is close enough to interrupt a slow action such as mining.
    fn threatened(&self) -> bool {
        self.live() && self.nearest_mob().is_some_and(|m| m.0 <= REACH_M + 1.0)
    }

    /// Deal with every mob that has come close. The player reaches further and walks faster
    /// than a mob, so: hit while it comes, step back before it arrives, and repeat.
    fn defend(&mut self) -> Result<(), Stop> {
        if !self.live() || self.fighting {
            return Ok(());
        }
        self.fighting = true;
        let result = self.fight_nearby();
        self.fighting = false;
        result
    }

    /// Outrun mobs instead of fighting them: the player walks twice as fast, so a few
    /// quick moves without stopping to look win the time to mine or craft in peace.
    fn run_away(&mut self) -> Result<bool, Stop> {
        let mobs: Vec<Cell> = self.obs.visible_mobs.iter().map(|m| (m.x, m.z)).collect();
        let near = mobs.iter().filter(|m| self.distance(**m) <= SIGHT as f32).count();
        let weak = self.tier() < 2 || self.obs.player.health < 8.0;
        if !self.tactics.flee || !weak || near < 2 {
            return Ok(false);
        }
        let mut moved = false;
        for _ in 0..3 {
            let here = self.here();
            // Away from all of them, preferring ground already seen to be free.
            let gain = |c: Cell| mobs.iter().map(|m| dist2(*m, c)).min().unwrap_or(0) - mobs.iter().map(|m| dist2(*m, here)).min().unwrap_or(0);
            let mut goals = Vec::new();
            for turn in 0..16 {
                let angle = turn as f32 * std::f32::consts::TAU / 16.0;
                let c = (here.0 + (angle.cos() * SIGHT as f32) as i32, here.1 + (angle.sin() * SIGHT as f32) as i32);
                let open = self.map.get(&c).is_none_or(|b| b.is_none());
                if open && self.in_edge(c) && gain(c) > 0 {
                    goals.push((gain(c), self.map.contains_key(&c), c));
                }
            }
            goals.sort();
            let mut went = false;
            while let Some((_, _, to)) = goals.pop() {
                self.running = true;
                let result = self.step_to(to);
                self.running = false;
                if result? {
                    went = true;
                    break;
                }
            }
            if !went {
                break;
            }
            moved = true;
        }
        if moved {
            self.remember();
        }
        Ok(moved)
    }

    fn fight_nearby(&mut self) -> Result<(), Stop> {
        if self.run_away()? {
            return Ok(());
        }
        let mut hits = 0;
        let mut target: Option<Cell> = None;
        let mut waits = 0;
        let mut misses = 0;
        loop {
            if std::mem::take(&mut self.struck) {
                // Something hits that no picture shows. From further away it will be seen.
                let here = self.here();
                let to = self.hops().into_iter().filter(|c| self.surely_inside(*c) && dist2(here, *c) >= 16)
                    .map(|c| ((self.clearance(c).min(6.0) * 10.0) as i64, -dist2(here, c), c)).max();
                if let Some((_, _, to)) = to {
                    self.step_to(to)?;
                    continue;
                }
            }
            let Some((distance, nearest)) = self.nearest_mob().filter(|m| m.0 <= REACH_M + 1.0) else { break };
            // Stay on the mob that was hit last: spreading blows kills nothing.
            let at = target.filter(|_| self.tactics.focus)
                .and_then(|t| self.obs.visible_mobs.iter().map(|m| (m.x, m.z)).filter(|c| dist2(*c, t) <= 5 && self.in_reach(*c)).min_by_key(|c| (dist2(*c, t), *c)))
                .unwrap_or(nearest);
            if self.standing.is_none_or(|(cell, _)| cell != nearest) {
                self.standing = Some((nearest, self.obs.tick));
            }
            let stuck = distance > 1.7 && self.standing.is_some_and(|(_, since)| self.obs.tick >= since + 20);
            if stuck && distance > REACH_M {
                self.ignored.insert(nearest, self.obs.tick + 100);
                continue;
            }
            // A stuck mob cannot reach the player: no need to step back from it.
            if stuck {
            } else if distance < self.tactics.retreat_below || (self.obs.player.health < self.tactics.rest_below && distance <= REACH_M) {
                let mobs: Vec<Cell> = self.obs.visible_mobs.iter().map(|m| (m.x, m.z)).collect();
                let room = |c: Cell| mobs.iter().map(|m| dist2(*m, c)).min().unwrap_or(0);
                if self.tactics.wary {
                    // The best place to turn round and fight on: everybody far off, not further
                    // than it takes.
                    let best = self.hops().into_iter().filter(|c| self.surely_inside(*c))
                        .map(|c| ((self.clearance(c).min(6.0) * 10.0) as i64, -dist2(self.here(), c), c)).max();
                    if let Some((_, _, to)) = best.filter(|b| b.0 >= 30 && b.0 as f32 / 10.0 > distance) {
                        self.step_to(to)?;
                        continue;
                    }
                }
                let away = self.hops().into_iter().filter(|c| self.surely_inside(*c)).max_by_key(|c| (room(*c), *c));
                // A clear spot if there is one, otherwise any spot that is clearly better.
                let enough = if self.tactics.partial_retreat { self.tactics.room.min(distance + 2.0) } else { self.tactics.room };
                if let Some(to) = away.filter(|c| room(*c) as f32 >= enough.powi(2)) {
                    self.step_to(to)?;
                    continue;
                }
            }
            if distance > REACH_M {
                waits += 1;
                if waits > 5 && self.tactics.give_up {
                    self.ignored.insert(at, self.obs.tick + 60); // it is not coming
                    waits = 0;
                }
                self.glance(at); // let it come
                if self.hurt {
                    self.after_a_hit();
                }
                self.may_act()?;
                continue;
            }
            let refused = self.report.rejected;
            let damage = 1 + self.tier() as u32;
            self.must(GameAction::Attack { mob: mob_key(at) })?;
            if self.report.rejected == refused {
                misses = 0;
                target = Some(at);
                hits += damage;
                if hits >= 4 && self.nearest_mob().is_none_or(|m| dist2(m.1, at) > 4) {
                    self.mob_done = true;
                    hits = 0;
                }
            } else {
                if self.tactics.give_up {
                    self.ignored.insert(at, self.obs.tick + 15); // it moved, or never was there
                }
                // The glance after the blow has shown who is where. If it showed nobody, or the
                // same again and again, look around.
                misses += 1;
                if self.alert() && misses >= 3 {
                    // Three blows at nothing: whatever the pictures say, nobody is there. A real
                    // mob will turn up on another column.
                    self.ignored.insert(at, self.obs.tick + 150);
                    self.ignored.insert(nearest, self.obs.tick + 150);
                    misses = 0;
                }
                if !self.alert() || misses == 0 || self.nearest_mob().is_none_or(|m| m.0 > REACH_M + 1.0) {
                    self.remember();
                }
            }
        }
        Ok(())
    }

    /// Point at a column and click. The game acts on whatever the crosshair hits. The
    /// column may be higher or lower than the player, so the aim is raised and lowered
    /// until the outline of the wanted thing shows, a tenth of a second at a time.
    fn click(&mut self, at: Cell, wanted: fn(&Hit) -> bool) -> Option<Hit> {
        let mob = wanted(&Hit::Mob(0));
        self.in_the_way = false;
        if mob && self.alert() && !self.game.heights.is_empty() {
            // Low enough to meet a mob that has come one column closer as well. It is there or
            // it is not: trying every height would take longer than the blow.
            let known = self.levels.get(&at).map_or(0.0, |l| (l - self.own_level()) as f32);
            for up in [0.4, 0.9, 1.5, -0.4] {
                let aim = Pose::aim(self.obs.player.x, self.obs.player.z, (at.0 as f32 + 0.5, known + up, at.1 as f32 + 0.5));
                self.facing = aim.yaw;
                if let Some(hit @ Hit::Mob(_)) = crosshair(self.game, &aim) {
                    return Some(hit);
                }
                self.pass(1);
            }
            return None;
        }
        let mut levels = vec![0.0];
        if !self.game.heights.is_empty() {
            levels.extend([1.0, -1.0, 2.0, -2.0, 3.0, -3.0]);
            if let Some(known) = self.levels.get(&at).map(|l| (l - self.own_level()) as f32) {
                levels.retain(|l| *l != known);
                levels.insert(0, known);
            }
        }
        let mut last = None;
        for level in &levels {
            // The middle of a side first: an edge is easy to miss.
            for part in if wanted(&Hit::Ground(0, 0)) { &[0.0][..] } else if levels.len() == 1 { &[1.0][..] } else { &[0.7, 1.0][..] } {
                let (x, z) = (self.obs.player.x, self.obs.player.z);
                let aim = Pose::aim(x, z, (at.0 as f32 + 0.5, level + part, at.1 as f32 + 0.5));
                self.facing = aim.yaw;
                last = crosshair(self.game, &aim);
                if levels.len() == 1 {
                    return last; // flat ground: one aim, as before
                }
                let there = match last {
                    Some(Hit::Block(x, z) | Hit::Ground(x, z)) => (x, z) == at,
                    // Mobs do not stand still while the player aims: any mob will do.
                    Some(Hit::Mob(_)) => true,
                    None => false,
                };
                if there && last.as_ref().is_some_and(wanted) {
                    return last;
                }
                self.pass(1);
                if !mob && self.alert() && matches!(last, Some(Hit::Mob(_))) {
                    self.in_the_way = true;
                    return None;
                }
            }
        }
        last.filter(|_| levels.len() == 1)
    }

    /// In first person, replace the coordinates in an action by what the crosshair hits.
    fn through_crosshair(&mut self, action: GameAction) -> Option<GameAction> {
        if self.eyes == Eyes::Structured {
            return Some(action);
        }
        match action {
            GameAction::MineBlock { x, z } => match self.click((x, z), |h| matches!(h, Hit::Block(..)))? {
                Hit::Block(x, z) => Some(GameAction::MineBlock { x, z }),
                _ => None,
            },
            GameAction::PlaceBlock { x, z, block } => match self.click((x, z), |h| matches!(h, Hit::Ground(..)))? {
                Hit::Ground(x, z) => Some(GameAction::PlaceBlock { x, z, block }),
                _ => None,
            },
            GameAction::UseOn { item, x, z } => match self.click((x, z), |h| matches!(h, Hit::Ground(..)))? {
                Hit::Ground(x, z) => Some(GameAction::UseOn { item, x, z }),
                _ => None,
            },
            GameAction::Attack { mob } => match self.click(*self.mobs.get(&mob)?, |h| matches!(h, Hit::Mob(_)))? {
                Hit::Mob(id) => Some(GameAction::Attack { mob: id }),
                _ => None,
            },
            other => Some(other),
        }
    }

    /// Fold the current observation into the map.
    fn remember(&mut self) {
        let obs = self.look();
        self.learn(obs);
    }

    fn learn(&mut self, obs: GameObservation) {
        let hit = obs.player.health < self.obs.player.health;
        self.obs = obs;
        self.last_look = self.obs.tick;
        self.hurt = false;
        let here = self.here();
        self.include(here);
        let b = self.been;
        self.been = (b.0.min(here.0), b.1.max(here.0), b.2.min(here.1), b.3.max(here.1));
        for dx in -SIGHT..=SIGHT {
            for dz in -SIGHT..=SIGHT {
                let c = (here.0 + dx, here.1 + dz);
                if self.distance(c) <= SIGHT as f32 {
                    if (self.reader.is_none() && !self.tactics.in_view) || self.made_out.contains(&c) || c == here {
                        self.map.insert(c, None);
                    }
                    self.mobs.retain(|_, at| *at != c);
                }
            }
        }
        for b in self.obs.visible_blocks.clone() {
            self.map.insert((b.x, b.z), Some(b.block));
            self.include((b.x, b.z));
        }
        for m in self.obs.visible_mobs.clone() {
            self.mobs.insert(m.id, (m.x, m.z));
            self.include((m.x, m.z));
        }
        for dx in -SIGHT..=SIGHT {
            for dz in -SIGHT..=SIGHT {
                let c = (here.0 + dx, here.1 + dz);
                if self.distance(c) <= SIGHT as f32 && !self.map.contains_key(&c) {
                    *self.hidden.entry(c).or_default() += 1;
                }
            }
        }
        let settled = std::mem::take(&mut self.made_out);
        self.follow(Some(&settled));
        self.struck |= hit && self.alert() && !self.knows_who();
        self.report.cells_seen = self.map.len();
    }

    fn act(&mut self, action: GameAction) -> Result<(), GameError> {
        self.report.actions += 1;
        let moved = matches!(action, GameAction::MoveTo { .. });
        let attacked = if let GameAction::Attack { mob } = action { self.mobs.get(&mob).copied() } else { None };
        let changed = match action {
            GameAction::MineBlock { x, z } => Some(((x, z), None)),
            GameAction::PlaceBlock { x, z, block } => Some(((x, z), Some(block))),
            _ => None,
        };
        let aimed_at = match action {
            GameAction::MineBlock { x, z } => Some((x, z)),
            _ => None,
        };
        if let (true, GameAction::MoveTo { x, z }) = (self.tactics.trace, &action) {
            let here = self.here();
            eprintln!("t{} walk to ({}, {}) from {here:?}", self.game.tick, x.floor() as i32 - here.0, z.floor() as i32 - here.1);
        }
        if self.tactics.rove && self.live() && moved && !self.running && self.eyes != Eyes::Structured {
            let (result, shots) = self.walk_and_look(Some(&action));
            if let Err(e) = &result {
                if self.tactics.trace {
                    eprintln!("t{} refused {action:?}: {}", self.game.tick, e.code());
                }
                self.report.rejected += 1;
                self.pass(1); // trying takes a moment too
                self.read_hud();
                return result;
            }
            let obs = self.digest(shots);
            self.learn(obs);
            if self.hurt && self.obs.player.alive {
                self.after_a_hit();
            }
            return result;
        }
        if self.tactics.trace {
            eprintln!("t{} {action:?}", self.game.tick);
        }
        let result = match self.through_crosshair(action) {
            Some(action @ GameAction::MineBlock { .. }) if self.alert() => self.dig(&action),
            Some(action) if self.live() => self.game.apply_live(&action).map(|_| ()),
            Some(action) => self.game.apply(&action).map(|_| ()),
            None => Err(GameError::Unsupported { what: "crosshair missed".into() }),
        };
        let let_go = matches!(result, Err(GameError::GivenUp)) && self.game.player.health < self.obs.player.health;
        if let (Err(_), Some(cell), false) = (&result, aimed_at, self.eyes == Eyes::Structured || self.in_the_way || let_go) {
            self.wrong.insert(cell);
            self.map.insert(cell, Some(BlockId::Bedrock));
        }
        if result.is_err() {
            self.report.rejected += 1;
        }
        if self.running && moved {
            self.read_hud();
            if result.is_ok() {
                self.include(self.here());
            }
        } else if self.tactics.look_behind && self.fighting && moved && result.is_ok() {
            // The mobs are behind: one frame back at them is enough.
            let here = self.here();
            let behind = self.mobs.values().copied().min_by_key(|c| (dist2(here, *c), *c));
            self.read_hud();
            self.include(self.here());
            match behind {
                Some(at) => self.glance(at),
                None => self.remember(),
            }
        } else if !self.live() || moved {
            self.remember();
        } else if let Some(at) = attacked {
            self.glance(at);
        } else if std::mem::take(&mut self.in_the_way) {
            self.glance(aimed_at.unwrap_or(self.here()));
        } else {
            self.read_hud();
            if result.is_ok() {
                changed.into_iter().for_each(|(cell, block)| {
                    self.map.insert(cell, block);
                });
            }
            if self.obs.tick >= self.last_look + 25 {
                self.remember();
            }
        }
        if self.hurt && self.obs.player.alive && !self.running {
            self.after_a_hit();
        }
        result
    }

    fn may_act(&self) -> Result<(), Stop> {
        if !self.obs.player.alive {
            return Err(Stop::Died);
        }
        if self.report.actions >= self.budget || self.deadline.is_some_and(|end| self.obs.tick >= end) {
            return Err(Stop::Budget);
        }
        Ok(())
    }

    fn pass(&mut self, ticks: u64) {
        if self.deadline.is_some() {
            self.game.advance_live(ticks);
        }
    }

    fn must(&mut self, action: GameAction) -> Result<(), Stop> {
        self.may_act()?;
        let slow = match action {
            GameAction::MineBlock { .. } => 15.0,
            GameAction::Craft { .. } | GameAction::Smelt { .. } | GameAction::PlaceBlock { .. } => 5.0,
            _ => 0.0,
        };
        if slow > 0.0 && self.alert() && !self.fighting {
            // Would a mob arrive before this is done?
            if self.struck || self.nearest_mob().is_some_and(|m| (m.0 - MOB_REACH) * STEP_TICKS as f32 <= slow) {
                self.defend()?;
                if let GameAction::MineBlock { x, z } = action {
                    if !self.in_reach((x, z)) {
                        return Ok(()); // the fight has led away; the caller comes back to it
                    }
                }
            }
        }
        let name = action.name().to_string();
        let forgive = self.eyes != Eyes::Structured && matches!(action, GameAction::MineBlock { .. } | GameAction::Attack { .. });
        match self.act(action) {
            // A misread picture costs the action, not the run.
            Err(_) if forgive => Ok(()),
            result => result.map_err(|e| Stop::Rejected { action: name, code: e.code().to_string() }),
        }
    }

    fn count(&self, item: ItemId) -> u32 {
        self.obs.inventory.iter().filter(|s| s.item == item).map(|s| s.count).sum()
    }

    /// The world ends before `to`, on the sides where `to` lies outside the box `i`.
    fn learn_edge(&mut self, to: Cell, i: (i32, i32, i32, i32)) {
        if to.0 < i.0 {
            self.edge.0 = self.edge.0.max(to.0);
        }
        if to.0 > i.1 {
            self.edge.1 = self.edge.1.min(to.0);
        }
        if to.1 < i.2 {
            self.edge.2 = self.edge.2.max(to.1);
        }
        if to.1 > i.3 {
            self.edge.3 = self.edge.3.min(to.1);
        }
    }

    /// One move to a seen, empty column. A rejection teaches the world edge.
    fn step_to(&mut self, to: Cell) -> Result<bool, Stop> {
        self.may_act()?;
        self.report.moves += 1;
        match self.act(GameAction::MoveTo { x: to.0 as f32 + 0.5, z: to.1 as f32 + 0.5 }) {
            Ok(()) => Ok(true),
            Err(GameError::OutOfBounds { .. }) => {
                let here = self.here();
                let box_ = if self.learned() { self.been } else { self.inside };
                let (out_x, out_z) = (to.0 < box_.0 || to.0 > box_.1, to.1 < box_.2 || to.1 > box_.3);
                if self.tactics.persist && out_x && out_z {
                    // Refused on a slant: only one of the two ways has to end the world, and
                    // blaming both would cut off ground that is there. Try them one by one.
                    self.map.insert(to, Some(BlockId::Bedrock));
                    return if (to.0, here.1) != here && self.step_to((to.0, here.1))? { Ok(true) } else { self.step_to((here.0, to.1)) };
                }
                let before = self.edge;
                self.learn_edge(to, self.inside);
                if self.edge == before {
                    // Something was read beyond the edge and taken for a part of the world:
                    // only the ground walked on counts. Without this the agent would try the
                    // same step for ever.
                    self.inside = self.been;
                    self.learn_edge(to, self.been);
                }
                Ok(false)
            }
            // Misread as empty: remember an obstacle there and go another way.
            Err(GameError::Blocked { .. }) => {
                self.map.insert(to, Some(BlockId::Bedrock));
                Ok(false)
            }
            Err(e) => Err(Stop::Rejected { action: "move_to".into(), code: e.code().into() }),
        }
    }

    /// Seen, empty columns one move away.
    fn hops(&self) -> Vec<Cell> {
        let here = self.here();
        self.map
            .range((here.0 - SIGHT, i32::MIN)..=(here.0 + SIGHT, i32::MAX))
            .filter(|(c, b)| b.is_none() && **c != here && self.in_edge(**c) && dist2(here, **c) <= (SIGHT * SIGHT) as i64)
            .map(|(c, _)| *c)
            .collect()
    }

    fn unseen_around(&self, c: Cell) -> i64 {
        let mut n = 0;
        for dx in -SIGHT..=SIGHT {
            for dz in -SIGHT..=SIGHT {
                let p = (c.0 + dx, c.1 + dz);
                if dist2(c, p) <= (SIGHT * SIGHT) as i64 && self.in_edge(p) && !self.map.contains_key(&p) && self.hidden.get(&p).is_none_or(|n| *n < HIDDEN_LOOKS) {
                    n += 1;
                }
            }
        }
        n
    }

    /// Move once so that new columns come into view. `Ok(false)` = nothing left to see.
    fn explore(&mut self) -> Result<bool, Stop> {
        self.defend()?;
        self.pick_up_on_the_way()?;
        let here = self.here();
        // Prefer a step that shows the most new ground; one that is certainly inside the
        // world wins ties, so the edge costs few rejected moves.
        let best = self
            .hops()
            .into_iter()
            .map(|c| (self.unseen_around(c), self.surely_inside(c), -dist2(here, c), c))
            .filter(|k| k.0 > 0)
            .max();
        if let Some((_, _, _, to)) = best {
            self.step_to(to)?;
            return Ok(true);
        }
        let far = self
            .map
            .iter()
            .filter(|(c, b)| b.is_none() && self.in_edge(**c) && self.unseen_around(**c) > 0)
            .map(|(c, _)| *c)
            .min_by_key(|c| (dist2(here, *c), *c));
        match far {
            Some(goal) => self.hop_towards(goal),
            None => Ok(false),
        }
    }

    fn hop_towards(&mut self, goal: Cell) -> Result<bool, Stop> {
        self.defend()?;
        self.pick_up_on_the_way()?;
        let here = self.here();
        // A detour or a shorter step beats arriving in the middle of a group.
        let danger = |c: Cell| if self.tactics.wary && self.live() && self.clearance(c) < 2.5 { 1 } else { 0 };
        let steps: Vec<Cell> = self.hops().into_iter().filter(|c| dist2(*c, goal) < dist2(here, goal)).collect();
        match steps.into_iter().min_by_key(|c| (danger(*c), dist2(*c, goal), *c)) {
            Some(to) => {
                self.step_to(to)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn distance(&self, c: Cell) -> f32 {
        let (dx, dz) = (c.0 as f32 + 0.5 - self.obs.player.x, c.1 as f32 + 0.5 - self.obs.player.z);
        (dx * dx + dz * dz).sqrt()
    }

    fn in_reach(&self, c: Cell) -> bool {
        self.distance(c) <= REACH_M
    }

    fn tier(&self) -> u8 {
        self.obs.equipped.and_then(|i| i.tool()).map_or(0, |t| t.tier)
    }

    /// Take what later rungs need while it is within reach, instead of coming back for it.
    fn pick_up_on_the_way(&mut self) -> Result<(), Stop> {
        let tier = self.tier();
        let wanted = |agent: &Self, block: BlockId| match block {
            BlockId::Gravel => !agent.has_flint,
            BlockId::CoalOre => agent.count(ItemId::Coal) < agent.ore_left,
            BlockId::IronOre => agent.count(ItemId::IronOre) < agent.ore_left,
            _ => false,
        };
        let near: Vec<(Cell, BlockId)> = self
            .map
            .range((self.here().0 - SIGHT, i32::MIN)..=(self.here().0 + SIGHT, i32::MAX))
            .filter_map(|(c, b)| b.map(|b| (*c, b)))
            .filter(|(c, b)| self.in_reach(*c) && b.spec().required_tier <= tier)
            .collect();
        for (c, block) in near {
            if self.threatened() {
                break;
            }
            if wanted(self, block) {
                self.must(GameAction::MineBlock { x: c.0, z: c.1 })?;
                self.has_flint |= block == BlockId::Gravel;
            }
        }
        if !self.live() && tier >= 2 && !self.mob_done {
            let near = self.obs.visible_mobs.iter().find(|m| m.distance_m <= REACH_M).map(|m| m.id);
            if let Some(id) = near {
                self.fight(id)?;
            }
        }
        Ok(())
    }

    /// Hit until the mob is gone. It counts only if a blow landed: a mob that was a misread
    /// picture is struck off instead.
    fn fight(&mut self, id: u32) -> Result<(), Stop> {
        let mut landed = false;
        while self.obs.visible_mobs.iter().any(|m| m.id == id) {
            let refused = self.report.rejected;
            let at = self.mobs.get(&id).copied();
            self.must(GameAction::Attack { mob: id })?;
            if self.report.rejected > refused {
                self.wrong.extend(at);
                self.mobs.remove(&id);
                self.remember();
                break;
            }
            landed = true;
        }
        self.mob_done |= landed;
        Ok(())
    }

    fn walk_into_reach(&mut self, c: Cell) -> Result<bool, Stop> {
        while !self.in_reach(c) {
            if !self.hop_towards(c)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn nearest(&self, block: BlockId) -> Option<Cell> {
        let here = self.here();
        self.map.iter().filter(|(_, b)| **b == Some(block)).map(|(c, _)| *c).min_by_key(|c| (dist2(here, *c), *c))
    }

    /// One move towards the nearest distant sighting of `block`. `Ok(false)` = none left.
    fn follow_hint(&mut self, block: BlockId) -> Result<bool, Stop> {
        // What has been looked at up close is settled; a guess about it is worthless now.
        let map = &self.map;
        self.hints.retain(|c, _| !map.contains_key(c));
        let here = self.here();
        let Some(goal) = self.hints.iter().filter(|(_, b)| **b == block).map(|(c, _)| *c).min_by_key(|c| (dist2(here, *c), *c)) else {
            return Ok(false);
        };
        if !self.hop_towards(goal)? {
            self.hints.remove(&goal);
        }
        Ok(true)
    }

    fn find(&mut self, block: BlockId) -> Result<Cell, Stop> {
        loop {
            if let Some(c) = self.nearest(block) {
                return Ok(c);
            }
            if self.tactics.trace {
                let hint = self.hints.iter().filter(|(c, b)| **b == block && !self.map.contains_key(c)).count();
                eprintln!("t{} no {} known, {hint} hints; seen {} columns, edge {:?}", self.game.tick, block.id(), self.map.len(), self.edge);
            }
            if self.follow_hint(block)? {
                continue;
            }
            if !self.explore()? {
                return Err(Stop::NotFound { what: block.id().into() });
            }
        }
    }

    /// Mine until the inventory holds `want` of what `block` drops.
    fn gather(&mut self, block: BlockId, want: u32) -> Result<(), Stop> {
        let Some(item) = block.spec().drop_item else { return Ok(()) };
        while self.count(item) < want {
            self.defend()?;
            let at = self.find(block)?;
            if self.walk_into_reach(at)? {
                if self.threatened() {
                    // Mining here would mean being hit all the while: fight first, and the
                    // fight may end somewhere else.
                    let before = self.obs.tick;
                    self.defend()?;
                    if self.obs.tick > before {
                        continue;
                    }
                }
                self.must(GameAction::MineBlock { x: at.0, z: at.1 })?;
            } else {
                return Err(Stop::NotFound { what: block.id().into() });
            }
        }
        Ok(())
    }

    fn craft(&mut self, id: &str) -> Result<(), Stop> {
        if self.live() {
            // Crafting on while a mob is hitting is how runs end. A fight can end away from
            // the crafting table, so go back to it.
            self.defend()?;
            let table = self.stations.get(&BlockId::CraftingTable).copied();
            if let Some(at) = table.filter(|_| recipe(id).is_some_and(|r| r.station == Station::CraftingTable)) {
                self.walk_into_reach(at)?;
            }
        }
        self.must(GameAction::Craft { recipe: id.into() })
    }

    fn equip(&mut self, item: ItemId) -> Result<(), Stop> {
        self.must(GameAction::Equip { item: Some(item) })
    }

    /// Put a station on a free column next to the player.
    fn place(&mut self, block: BlockId) -> Result<(), Stop> {
        self.defend()?;
        let here = self.here();
        let mut spots: Vec<Cell> = self
            .map
            .iter()
            .filter(|(c, b)| {
                b.is_none() && **c != here && dist2(here, **c) <= 4 && self.surely_inside(**c) && !self.mobs.values().any(|m| m == *c)
            })
            .map(|(c, _)| *c)
            .collect();
        spots.sort_by_key(|c| (dist2(here, *c), *c));
        let mut last = Stop::NotFound { what: "free column".into() };
        for spot in spots {
            match self.must(GameAction::PlaceBlock { x: spot.0, z: spot.1, block }) {
                Ok(()) => {
                    self.stations.insert(block, spot);
                    return Ok(());
                }
                Err(Stop::Budget) => return Err(Stop::Budget),
                Err(other) => last = other,
            }
        }
        Err(last)
    }

    /// Take a station along: one action now is cheaper than walking back to it.
    fn pack(&mut self, block: BlockId) -> Result<(), Stop> {
        let Some(item) = block.spec().drop_item else { return Ok(()) };
        let Some(at) = self.stations.remove(&block) else { return Err(Stop::NotFound { what: block.id().into() }) };
        let had = self.count(item);
        self.walk_into_reach(at)?;
        for _ in 0..3 {
            if self.alert() {
                self.defend()?;
                self.walk_into_reach(at)?;
            }
            self.must(GameAction::MineBlock { x: at.0, z: at.1 })?;
            if self.count(item) > had {
                return Ok(());
            }
        }
        Err(Stop::NotFound { what: block.id().into() })
    }

    fn smelt(&mut self, count: u32) -> Result<(), Stop> {
        self.place(BlockId::Furnace)?;
        let want = self.count(ItemId::IronIngot) + count;
        self.must(GameAction::Smelt { count: Some(count) })?;
        for _ in 0..(count as u64 + 1) * SMELT_TICKS / 10 {
            if self.count(ItemId::IronIngot) >= want {
                self.ore_left -= count;
                return if self.ore_left > 0 { self.pack(BlockId::Furnace) } else { Ok(()) };
            }
            if self.deadline.is_some() {
                self.pass(10);
                self.remember();
                self.may_act()?;
                self.defend()?;
            } else {
                self.game.advance(10);
            }
            // Waiting only needs the inventory, not another look around.
            self.obs.inventory = self.game.observation().inventory;
        }
        Err(Stop::NotFound { what: "iron_ingot".into() })
    }

    fn hunt(&mut self) -> Result<(), Stop> {
        while !self.mob_done {
            let here = self.here();
            // A mob given up on is not worth walking to; looking elsewhere also lets time pass.
            let ignored = |c: &Cell| self.ignored.get(c).is_some_and(|until| *until > self.obs.tick);
            let known = self.mobs.iter().filter(|(_, c)| !ignored(c)).map(|(id, c)| (dist2(here, *c), *id, *c)).min();
            let Some((_, id, at)) = known else {
                if !self.explore()? {
                    return Err(Stop::NotFound { what: "hostile mob".into() });
                }
                continue;
            };
            if !self.walk_into_reach(at)? {
                return Err(Stop::NotFound { what: "hostile mob".into() });
            }
            if self.live() {
                let before = self.obs.tick;
                self.defend()?;
                if self.obs.tick == before {
                    self.remember(); // nothing to fight here after all: look again
                    self.may_act()?;
                }
            } else {
                self.fight(id)?
            }
        }
        Ok(())
    }

    fn portal(&mut self) -> Result<(), Stop> {
        let ring = |c: Cell| (-1..=1).flat_map(move |dx| (-1..=1).map(move |dz| (c.0 + dx, c.1 + dz)));
        let here = self.here();
        let site = self
            .map
            .keys()
            .copied()
            .filter(|c| {
                ring(*c).all(|p| {
                    self.surely_inside(p) && self.map.get(&p) == Some(&None) && !self.mobs.values().any(|m| *m == p)
                })
            })
            .min_by_key(|c| {
                // A frame is built on even ground: a column two blocks up shows no top to
                // put anything on.
                let level = |p: Cell| self.levels.get(&p).copied();
                let steep: i32 = ring(*c).map(|p| level(p).zip(level(*c)).map_or(1, |(a, b)| (a - b).abs() * 4)).sum();
                (dist2(here, *c) + if self.tactics.persist && !self.levels.is_empty() { steep as i64 * 8 } else { 0 }, *c)
            })
            .ok_or(Stop::NotFound { what: "portal site".into() })?;
        while self.here() != site {
            if !self.hop_towards(site)? {
                return Err(Stop::NotFound { what: "path to portal site".into() });
            }
        }
        let mut frame: Vec<Cell> = ring(site).filter(|p| *p != site).collect();
        frame.sort_by_key(|p| std::cmp::Reverse(dist2(site, *p)));
        for p in frame {
            self.must(GameAction::PlaceBlock { x: p.0, z: p.1, block: BlockId::Obsidian })?;
        }
        self.must(GameAction::UseOn { item: ItemId::FlintAndSteel, x: site.0, z: site.1 })?;
        self.must(GameAction::EnterPortal)
    }

    /// Make sure of `n` of an item that comes from wood: fell trees and craft as needed.
    fn have_wooden(&mut self, item: ItemId, n: u32) -> Result<(), Stop> {
        while self.count(item) < n {
            self.may_act()?;
            match item {
                ItemId::Planks => {
                    if self.count(ItemId::Log) == 0 {
                        self.gather(BlockId::Log, 1)?;
                    }
                    self.craft("planks")?;
                }
                ItemId::Stick => {
                    self.have_wooden(ItemId::Planks, 2)?;
                    self.craft("sticks")?;
                }
                _ => {
                    self.have_wooden(ItemId::Planks, 4)?;
                    self.craft("crafting_table")?;
                }
            }
        }
        Ok(())
    }

    /// Craft something that needs a crafting table, which is put down here and taken along
    /// afterwards. One that was left behind or lost is made anew.
    fn craft_at_table(&mut self, id: &str) -> Result<(), Stop> {
        let table = self.stations.get(&BlockId::CraftingTable).copied();
        if !table.is_some_and(|at| self.in_reach(at)) {
            self.stations.remove(&BlockId::CraftingTable);
            self.have_wooden(ItemId::CraftingTable, 1)?;
            self.place(BlockId::CraftingTable)?;
        }
        self.craft(id)
    }

    fn leave_table(&mut self) {
        // Nice to keep, not worth ending a run for.
        let _ = self.pack(BlockId::CraftingTable);
    }

    fn owns(&self, items: &[ItemId]) -> bool {
        items.iter().any(|i| self.count(*i) > 0) || items.iter().any(|i| self.obs.equipped == Some(*i))
    }

    fn get_wooden_pickaxe(&mut self) -> Result<(), Stop> {
        if !self.owns(&[ItemId::WoodenPickaxe, ItemId::StonePickaxe, ItemId::IronPickaxe]) {
            // All the wood at once: table 4, pickaxe 3, sticks 2.
            if self.count(ItemId::Planks) + 4 * self.count(ItemId::Log) + 4 * self.count(ItemId::CraftingTable) < 9 {
                self.gather(BlockId::Log, 3)?;
            }
            self.have_wooden(ItemId::Stick, 2)?;
            if !self.stations.contains_key(&BlockId::CraftingTable) {
                self.have_wooden(ItemId::CraftingTable, 1)?;
            }
            self.have_wooden(ItemId::Planks, 3)?;
            self.craft_at_table("wooden_pickaxe")?;
            self.leave_table();
        }
        self.equip(ItemId::WoodenPickaxe)
    }

    fn get_stone_tools(&mut self) -> Result<(), Stop> {
        let (pickaxe, furnace) = (self.owns(&[ItemId::StonePickaxe, ItemId::IronPickaxe]), self.count(ItemId::Furnace) > 0 || self.stations.contains_key(&BlockId::Furnace));
        if !pickaxe || !furnace {
            self.gather(BlockId::Stone, if pickaxe { 0 } else { 3 } + if furnace { 0 } else { 8 })?;
            if !pickaxe {
                self.have_wooden(ItemId::Stick, 2)?;
                self.craft_at_table("stone_pickaxe")?;
            }
            if !furnace {
                self.craft_at_table("furnace")?;
            }
            self.leave_table();
        }
        self.equip(ItemId::StonePickaxe)
    }

    fn get_ingots(&mut self, n: u32) -> Result<(), Stop> {
        let have = self.count(ItemId::IronIngot);
        if have < n {
            self.gather(BlockId::CoalOre, n - have)?;
            self.gather(BlockId::IronOre, n - have)?;
            if self.count(ItemId::Furnace) == 0 {
                let near = self.stations.get(&BlockId::Furnace).copied();
                if near.is_none() || self.pack(BlockId::Furnace).is_err() {
                    self.gather(BlockId::Stone, 8)?;
                    self.craft_at_table("furnace")?;
                    self.leave_table();
                }
            }
            self.smelt(n - have)?;
        }
        Ok(())
    }

    fn get_flint_and_steel(&mut self) -> Result<(), Stop> {
        if self.count(ItemId::FlintAndSteel) == 0 {
            self.get_ingots(1)?;
            if self.count(ItemId::Flint) == 0 {
                self.has_flint = false;
                self.gather(BlockId::Gravel, 1)?;
            }
            self.has_flint = true;
            self.craft("flint_and_steel")?;
        }
        Ok(())
    }

    fn get_iron_pickaxe(&mut self) -> Result<(), Stop> {
        if !self.owns(&[ItemId::IronPickaxe]) {
            self.ore_left = 3;
            self.get_ingots(3)?;
            self.have_wooden(ItemId::Stick, 2)?;
            self.craft_at_table("iron_pickaxe")?;
        }
        self.equip(ItemId::IronPickaxe)
    }

    fn go_to_nether(&mut self) -> Result<(), Stop> {
        self.gather(BlockId::Obsidian, 8)?;
        self.portal()
    }

    /// Everything has been seen and what is needed is not there: then something was misread.
    /// Walk somewhere else and get to know the world again; a second picture, from another
    /// place and in another light, is a second chance.
    fn look_afresh(&mut self) -> Result<(), Stop> {
        let here = self.here();
        if self.tactics.trace {
            // What is really left, and what it is taken for.
            let left: Vec<_> = self.game.blocks.iter().filter(|(_, b)| matches!(b, BlockId::IronOre | BlockId::CoalOre | BlockId::Obsidian | BlockId::Gravel))
                .map(|(c, b)| (*c, *b, self.map.get(c).copied(), self.hidden.get(c).copied().unwrap_or(0))).filter(|(_, b, known, _)| *known != Some(Some(*b))).collect();
            eprintln!("t{} seen everything, carrying {:?}; not recognised: {left:?}", self.game.tick, self.obs.inventory.iter().map(|s| (s.item, s.count)).collect::<Vec<_>>());
        }
        let away = self.hops().into_iter().max_by_key(|c| (dist2(here, *c), *c));
        if let Some(to) = away {
            self.step_to(to)?;
        }
        let kept: Vec<Cell> = self.stations.values().copied().collect();
        let here = self.here();
        self.map.retain(|c, _| kept.contains(c) || dist2(here, *c) <= 4);
        self.hidden.clear();
        self.hints.clear();
        self.remember();
        Ok(())
    }

    /// [`Self::climb`] that does not give up. Every step starts from what the player has now,
    /// so one that went wrong is simply done again, after another look around.
    fn climb_on(&mut self) -> Result<(), Stop> {
        let steps: [fn(&mut Self) -> Result<(), Stop>; 7] = [
            Self::get_wooden_pickaxe,
            Self::get_stone_tools,
            |a| a.get_ingots(1),
            // If no mob is left anywhere, one has been killed.
            |a| match a.hunt() {
                Err(Stop::NotFound { .. }) => Ok(()),
                other => other,
            },
            Self::get_flint_and_steel,
            Self::get_iron_pickaxe,
            Self::go_to_nether,
        ];
        for step in steps {
            let mut tries = 0;
            while let Err(stop) = step(self) {
                tries += 1;
                // Real time ends the run by itself; without it, stop at some point.
                if matches!(stop, Stop::Budget | Stop::Died) || (tries > 8 && !self.live()) {
                    return Err(stop);
                }
                self.may_act()?;
                self.wrong.clear();
                self.remember();
                self.defend()?;
                if !self.explore()? {
                    self.look_afresh()?;
                }
            }
        }
        Ok(())
    }

    fn climb(&mut self) -> Result<(), Stop> {
        if self.tactics.persist {
            return self.climb_on();
        }
        self.gather(BlockId::Log, 3)?;
        for _ in 0..3 {
            self.craft("planks")?;
        }
        self.craft("sticks")?;
        self.craft("crafting_table")?;
        self.place(BlockId::CraftingTable)?;
        self.craft("wooden_pickaxe")?;
        self.pack(BlockId::CraftingTable)?;
        self.equip(ItemId::WoodenPickaxe)?;

        self.gather(BlockId::Stone, 11)?;
        self.place(BlockId::CraftingTable)?;
        self.craft("stone_pickaxe")?;
        self.equip(ItemId::StonePickaxe)?;
        self.craft("furnace")?;
        self.pack(BlockId::CraftingTable)?;

        self.gather(BlockId::CoalOre, 1)?;
        self.gather(BlockId::IronOre, 1)?;
        self.smelt(1)?;
        self.hunt()?;
        self.gather(BlockId::Gravel, 1)?;
        self.has_flint = true;
        self.craft("flint_and_steel")?;

        self.gather(BlockId::CoalOre, 3)?;
        self.gather(BlockId::IronOre, 3)?;
        self.smelt(3)?;
        self.craft("sticks")?;
        self.place(BlockId::CraftingTable)?;
        self.craft("iron_pickaxe")?;
        self.equip(ItemId::IronPickaxe)?;
        self.gather(BlockId::Obsidian, 8)?;
        self.portal()
    }
}

/// Climb the ladder from observations alone, spending at most `budget` actions.
/// The caller reads the score from the oracle afterwards; the agent never does.
pub fn run_observation_ladder(game: &mut GameState, budget: u32) -> ObserverReport {
    run_ladder_with(game, budget, Eyes::Structured)
}

/// [`run_observation_ladder`] with a choice of [`Eyes`].
pub fn run_ladder_with(game: &mut GameState, budget: u32, eyes: Eyes) -> ObserverReport {
    let mut agent = Agent::new(game, budget, eyes, None);
    let stop = agent.climb().err();
    agent.report.stop = stop;
    agent.report
}

/// First person in real time: every action and look takes game time, mobs hunt and hit,
/// and the run ends after `ticks` (0.1 s each).
pub fn run_ladder_live(game: &mut GameState, ticks: u64, light: Light) -> ObserverReport {
    run_ladder_live_with(game, ticks, light, Tactics::default())
}

/// [`run_ladder_live`] with other fighting distances.
pub fn run_ladder_live_with(game: &mut GameState, ticks: u64, light: Light, tactics: Tactics) -> ObserverReport {
    let mut agent = Agent::new(game, u32::MAX, Eyes::FirstPerson(light), None);
    agent.deadline = Some(ticks);
    agent.tactics = tactics;
    let stop = agent.climb().err();
    agent.report.stop = stop;
    agent.report
}

/// [`run_ladder_live_with`] with a learned reader for the pictures. Its thinking time counts.
pub fn run_ladder_live_reader(game: &mut GameState, ticks: u64, light: Light, tactics: Tactics, reader: &mut dyn LookReader) -> ObserverReport {
    let mut agent = Agent::new(game, u32::MAX, Eyes::FirstPerson(light), Some(reader));
    agent.deadline = Some(ticks);
    agent.tactics = tactics;
    let stop = agent.climb().err();
    agent.report.stop = stop;
    agent.report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(game: &mut GameState) -> Agent<'_> {
        let mut a = Agent::new(game, u32::MAX, Eyes::FirstPerson(Light { seed: 1, min_level: 1.0, noise: 0 }), None);
        a.deadline = Some(6000);
        a.tactics = Tactics { track: true, rove: true, ..Tactics::default() };
        a
    }

    fn empty() -> GameState {
        let mut g = GameState::new(3, (48, 48), (24.0, 24.0));
        g.blocks.clear();
        g.mobs.clear();
        g
    }

    fn track(cell: Cell, now: u64) -> Track {
        Track { cell, moved: now, seen: now }
    }

    fn mob(id: u32, at: Cell) -> HostileMob {
        HostileMob { id, kind: "zombie".into(), x: at.0, z: at.1, hp: 4, max_hp: 4 }
    }

    #[test]
    fn no_look_around_when_it_is_plain_who_hits() {
        let mut g = empty();
        let mut a = agent(&mut g);
        a.tactics.alert = true;
        let start = a.game.tick;
        a.obs.visible_mobs = vec![VisibleMob { id: 1, kind: "seen".into(), x: 25, z: 24, hp: 0, distance_m: 1.0 }];
        a.hurt = true;
        a.after_a_hit();
        assert_eq!((a.game.tick, a.hurt, a.struck), (start, false, false));
        // Nobody in sight: look, and if that shows nobody either, get away from the place.
        a.obs.visible_mobs.clear();
        a.hurt = true;
        a.after_a_hit();
        assert!(a.game.tick > start && a.struck);
        a.include((16, 24)); // it knows that the world goes on there
        let before = a.here();
        a.fight_nearby().unwrap();
        assert!(dist2(before, a.here()) >= 16 && !a.struck);
    }

    #[test]
    fn a_blow_at_nothing_is_over_quickly() {
        let mut g = empty();
        g.raise_hills(3);
        let mut a = agent(&mut g);
        a.tactics.alert = true;
        a.mobs.insert(7, (27, 24));
        let start = a.game.tick;
        assert!(a.through_crosshair(GameAction::Attack { mob: 7 }).is_none());
        assert!(a.game.tick - start <= 4, "{}", a.game.tick - start);
    }

    #[test]
    fn the_hands_stop_when_something_hits_or_it_takes_too_long() {
        let mut g = empty();
        g.blocks.insert((27, 24), BlockId::Obsidian);
        let mut a = agent(&mut g);
        a.tactics.alert = true;
        a.map.insert((27, 24), Some(BlockId::Log));
        let start = a.game.tick;
        // Taken for a log: after the time a log takes, it is not one.
        assert_eq!(a.act(GameAction::MineBlock { x: 27, z: 24 }).unwrap_err(), GameError::GivenUp);
        assert!(a.game.tick - start < 30 && a.wrong.contains(&(27, 24)));

        let mut g = empty();
        g.blocks.insert((27, 24), BlockId::Log);
        g.mobs = vec![mob(0, (24, 25))];
        let mut a = agent(&mut g);
        a.tactics.alert = true;
        a.map.insert((27, 24), Some(BlockId::Log));
        let start = a.game.tick;
        assert_eq!(a.act(GameAction::MineBlock { x: 27, z: 24 }).unwrap_err(), GameError::GivenUp);
        assert!(a.game.player.health < 20.0 && !a.wrong.contains(&(27, 24)), "a blow says nothing about the block");
        assert!(a.game.block_at(27, 24).is_some() && a.game.tick > start);
    }

    #[test]
    fn turning_takes_two_ticks_a_quarter_and_nothing_when_already_facing() {
        let mut g = empty();
        let mut a = agent(&mut g);
        a.facing = 0.0;
        let quarter = std::f32::consts::FRAC_PI_2;
        assert_eq!([0.0, quarter / 2.0, quarter, 2.0 * quarter, 3.0 * quarter].map(|y| a.turn_ticks(y)), [0, 1, 2, 4, 2]);
        // A look around from here: four directions, the last one three quarter turns away.
        assert_eq!(a.round().iter().map(|(_, at)| *at).collect::<Vec<_>>(), [0, 2, 4, 6]);
    }

    #[test]
    fn a_remembered_mob_comes_closer_the_way_mobs_do() {
        let mut g = empty();
        let here = (24, 24);
        for at in [(31, 26), (24, 17), (19, 29)] {
            let mut truth = empty();
            truth.mobs.push(crate::state::HostileMob { id: 0, kind: "zombie".into(), x: at.0, z: at.1, hp: 4, max_hp: 4 });
            let a = agent(&mut g);
            assert_eq!(a.here(), here);
            for steps in 1..=8u64 {
                truth.advance_live(5);
                assert_eq!(a.walked(at, steps), (truth.mobs[0].x, truth.mobs[0].z), "from {at:?} after {steps}");
            }
        }
    }

    #[test]
    fn a_thing_misread_beyond_the_edge_does_not_hide_the_edge() {
        let mut g = GameState::new(3, (48, 48), (2.5, 20.5));
        g.blocks.clear();
        g.mobs.clear();
        let mut a = agent(&mut g);
        a.include((-4, 20)); // a block read where there is no world
        a.map.insert((-1, 20), None);
        assert_eq!(a.step_to((-1, 20)), Ok(false));
        assert_eq!(a.edge.0, -1);
        assert!(!a.hops().contains(&(-1, 20)), "it would be tried again and again");
        assert_eq!(a.inside.0, 2);
    }

    #[test]
    fn a_refusal_on_a_slant_does_not_cut_the_world_in_half() {
        let mut g = GameState::new(3, (48, 48), (4.5, 20.5));
        g.blocks.clear();
        g.mobs.clear();
        let mut a = agent(&mut g);
        a.tactics.persist = true;
        a.inside = (4, 4, 20, 20);
        a.map.insert((-1, 25), None);
        // West is the edge, south is not: the step ends up going south.
        assert_eq!(a.step_to((-1, 25)), Ok(true));
        assert_eq!((a.edge.0, a.edge.3), (-1, i32::MAX));
        assert_eq!(a.here(), (4, 25));
    }

    #[test]
    fn what_it_has_set_up_itself_it_knows_without_looking() {
        struct AllStone;
        impl LookReader for AllStone {
            fn read(&mut self, _: &[(crate::render::GameFrame, Pose)]) -> (Vec<crate::stereo_view::StereoColumn>, u64) {
                let stone = |cell: Cell| crate::stereo_view::StereoColumn { cell, level: 0, seen: Some(Seen::Block(BlockId::Stone)) };
                let mob = crate::stereo_view::StereoColumn { cell: (22, 24), level: 0, seen: Some(Seen::Mob) };
                (vec![stone((25, 24)), stone((26, 24)), mob], 0)
            }
        }
        let mut g = empty();
        let (mut reader, light) = (AllStone, Light { seed: 1, min_level: 1.0, noise: 0 });
        let mut a = Agent::new(&mut g, u32::MAX, Eyes::FirstPerson(light), Some(&mut reader));
        a.stations = BTreeMap::from([(BlockId::Furnace, (25, 24)), (BlockId::CraftingTable, (22, 24))]);
        let pose = Pose { x: 24.5, z: 24.5, yaw: 0.0, pitch: 0.0 };
        let frame = render_from(a.game, &pose, 0.0, &light, 1);
        let seen: BTreeMap<Cell, Option<Seen>> = a.read(&[(frame, pose)], &light).into_iter().collect();
        assert_eq!(seen[&(25, 24)], Some(Seen::Block(BlockId::Furnace)), "a furnace is made of stone and looks like one");
        assert_eq!((seen[&(26, 24)], seen[&(22, 24)]), (Some(Seen::Block(BlockId::Stone)), Some(Seen::Mob)), "a stone stays a stone, and a mob in the way is a mob");
    }

    #[test]
    fn a_mob_out_of_view_is_kept_and_one_that_is_not_there_is_dropped() {
        let mut g = empty();
        let mut a = agent(&mut g);
        let now = a.obs.tick;
        a.tracks = vec![track((30, 24), now)];
        // Time passes without a picture: it has come two columns closer.
        a.obs.tick += 10;
        a.follow(None);
        assert_eq!(a.tracks.iter().map(|t| t.cell).collect::<Vec<_>>(), [(28, 24)]);
        assert_eq!(a.nearest_mob().unwrap().1, (28, 24));
        // A picture of the other side says nothing about it, one of its place does.
        let look_at = |a: &mut Agent, cell: Cell| {
            a.obs.visible_mobs.retain(|m| (m.x, m.z) != cell); // as `glance` does with what it settles
            a.follow(Some(&BTreeSet::from([cell])));
        };
        look_at(&mut a, (20, 24));
        assert_eq!(a.tracks.len(), 1);
        look_at(&mut a, (28, 24));
        assert!(a.tracks.is_empty() && a.nearest_mob().is_none());
        // And nobody is remembered for ever.
        a.tracks = vec![track((30, 24), a.obs.tick)];
        a.obs.tick += FORGET_TICKS + 1;
        a.follow(None);
        assert!(a.tracks.is_empty());
    }
}
