//! The other kind of match on our own island: a raid. Nobody has to be the last. Whoever plays begins somewhere in the works (foundry.rs), searches what
//! stands there, fills a bag that gets heavy (bag.rs, wares.rs), and has to be out of the gate before the time is up. What he carries out counts; who dies or
//! comes too late has nothing. Four weak ones keep to their part of the works.
//!
//! Walking, doors, guns, armour, lamps, leaning and hearing are those of every match. What is here hangs on them at few places, and without [`Mode::Raid`] none
//! of it is asked. Keys: `f` takes up and begins to search, `Tab` opens the bag, the wheel goes through it and `g` lets go what is chosen.
//!
//! **Still to come, and where it belongs:** gates that want a key or a sign, more than one: [`Plan::exit`]. Kinds of rounds, dressings that dress, keys:
//! [`wares::Sort`]. What stays in somebody's keeping between two raids: whoever reads [`RaidTruth`]. A leader of the four who comes late: `begins_raid`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sandbox_world::rng::Rng;
use serde::{Deserialize, Serialize};

use super::armour::Kit;
use super::bag::{self, Bag};
use super::body::Body;
use super::crew::Crew;
use super::foundry::{self, Plan, Stand};
use super::kit::{Find, Lying, Near, Parts, KINDS, Piece, Want, LAMP, RAIL};
use super::rounds::{Origin, Pouch, CODES, KINDS as ROUND_KINDS};
use super::wares::{self, of, Sort, CARTON, MEDKIT};
use super::ways::Ways;
use super::sound::Floor;
use super::survivor::on_trial;
use super::world::{turn_between, Battle, BattleConfig, Fighter, Loot, LootKind, Solid};
use super::{Level, SoundKind, StepInput, STEPS_PER_S};

/// What a match is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// To be the last while the zone shrinks.
    #[default]
    Zone,
    /// To carry something out in time.
    Raid,
}

impl Mode {
    pub fn is_zone(&self) -> bool {
        *self == Mode::Zone
    }
}

/// Seconds until the gate shuts for good, and that it takes to leave by it.
pub const LASTS_S: u32 = 420;
pub const LEAVES_S: u32 = 7;
pub const LEAVES: u32 = LEAVES_S * STEPS_PER_S;
pub const LASTS: u64 = LASTS_S as u64 * STEPS_PER_S as u64;
pub const BOTS: u32 = super::crew::OTHERS;
/// None of them begins nearer to the player, nor where he could see him.
const BEGINS_M: f32 = 24.0;
/// From so near a thing is taken up, and something is searched.
const REACH_M: f32 = 1.8;
const SEARCHES_M: f32 = 1.6;
/// Every so many steps of a search something is heard of it.
const RUMMAGES: u32 = 20;
/// How fast one of the four goes about, and how fast after somebody he knows of.
const STROLLS: f32 = 2.2;
const GOES_AFTER: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Out,
    Dead,
    Late,
}

/// A thing on the floor.
#[derive(Clone, Copy, Debug)]
pub struct Lies {
    pub ware: u8,
    pub at: [f32; 3],
    pub found: bool,
    pub left: u8,
    pub taken: bool,
}

/// Something at the feet of the player that would go into the bag: where it is kept, and what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stow {
    Lies(usize),
    /// A helmet or a vest among the things of every match, a gun or a part among those of kit.rs.
    Loot(usize),
    Lying(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtFeet {
    pub stow: Stow,
    pub ware: u8,
    pub found: bool,
    pub left: u8,
    /// It has room in the bag.
    pub room: bool,
}

/// Which line of the table a gun or a part is. What is worn before the eyes or on the ears has none yet: it is put on and not stowed.
pub fn ware_of(what: &Find) -> Option<u8> {
    match what {
        Find::Gun(p) => Some(wares::GUN + p.gun % 4),
        Find::Part { slot, kind } => Some(wares::PART + KINDS[..*slot as usize].iter().sum::<u8>() + kind - 1),
        Find::Wear(_) | Find::Drone { .. } | Find::Wire => None,
    }
}

/// What is still in something that can be searched.
#[derive(Clone, Debug)]
pub struct Holds {
    pub stand: Stand,
    pub left: Vec<u8>,
    pub searched: bool,
}

/// The works, and the ways through them. It never changes.
#[derive(Debug, Default)]
pub struct Stage {
    pub plan: Plan,
    pub ways: Ways,
}

/// Where one of the four is going.
#[derive(Clone, Debug, Default)]
struct Walk {
    way: Vec<[f32; 3]>,
    rests: u32,
    stuck: u32,
    after: u64,
}

#[derive(Clone, Debug)]
pub struct Raid {
    pub stage: Arc<Stage>,
    pub bag: Bag,
    pub open: bool,
    /// Which thing in the bag is chosen.
    pub chosen: usize,
    pub lying: Vec<Lies>,
    pub chests: Vec<Holds>,
    /// What is being searched, and the steps since it was begun.
    pub search: Option<(usize, u32)>,
    /// Doors that are locked, by their number, and the key they want.
    pub locks: Vec<(u32, u8)>,
    /// Steps in a gate without having left it, and which gate that is.
    pub leaving: u32,
    pub at_gate: Option<usize>,
    pub end: Option<End>,
    /// The rounds the player has, and which kind each of the others fires.
    pub pouch: Pouch,
    pub kinds: Vec<u8>,
    /// Of guns and parts on the floor, by their number; and of helmets and vests there which were his. What he brought along is nothing he found.
    pub origins: HashMap<usize, Origin>,
    pub own_loot: HashSet<usize>,
    /// Whether the first and the second gun are those he brought, and the helmet and the vest.
    pub own_guns: [bool; 2],
    pub own_worn: [bool; 2],
    /// Who the others are (crew.rs).
    pub crew: Crew,
    /// The seven parts of everybody (body.rs), and how often the player saw to his.
    pub bodies: Vec<Body>,
    pub treated: u32,
    /// On trial: steel sounds like all else, and no search is heard.
    pub quiet: bool,
    /// On trial: nobody gets hungry or thirsty.
    pub fed: bool,
    walks: Vec<Walk>,
    searched: u32,
    dropped: u32,
}

/// What of all this belongs to one player: it is put aside with his seat (seats.rs), and that of whoever sits there is in [`Raid`].
#[derive(Clone, Debug, Default)]
pub struct Pack {
    pub bag: Bag,
    open: bool,
    chosen: usize,
    search: Option<(usize, u32)>,
    leaving: u32,
    at_gate: Option<usize>,
    pub pouch: Pouch,
    own_guns: [bool; 2],
    own_worn: [bool; 2],
    treated: u32,
    searched: u32,
    dropped: u32,
}

impl Raid {
    /// Another sits down: what is his comes, and what was there goes with the one who leaves.
    pub(super) fn changes_hands(&mut self, p: &mut Pack) {
        macro_rules! swaps { ($($field:ident),+) => { $(std::mem::swap(&mut self.$field, &mut p.$field);)+ }; }
        swaps!(bag, open, chosen, search, leaving, at_gate, pouch, own_guns, own_worn, treated, searched, dropped);
    }

    /// What the first has with him, for those who begin beside him with the same.
    pub(super) fn pack_of_the_first(&self) -> Pack {
        Pack { bag: self.bag.clone(), pouch: self.pouch.clone(), own_guns: self.own_guns, own_worn: self.own_worn, ..Pack::default() }
    }
}

/// What a scorer may read. The player never gets it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RaidTruth {
    pub end: Option<End>,
    pub s: f32,
    /// What it was worth that he carried out: nothing unless he is out.
    pub carried_out: u32,
    /// What he had found and still had when it ended.
    pub had: u32,
    pub kg: f32,
    pub searched: u32,
    pub dropped: u32,
    /// By which gate he left, and how many doors he unlocked.
    pub gate: Option<usize>,
    pub unlocked: u32,
    pub treated: u32,
    /// Felled who had wanted no quarrel; and the boss.
    pub calm: u32,
    pub boss: bool,
}

impl BattleConfig {
    /// A raid through Foundry: the game of the field, won by carrying something out. `dark`: 0 for the day, 1 for the same works at night.
    pub fn raid(dark: f32) -> Self {
        Self::raid_on(super::maps::Map::Foundry, dark)
    }

    /// The same on any of the maps.
    pub fn raid_on(map: super::maps::Map, dark: f32) -> Self {
        let about = map.about();
        let dark = if map.is_sunless() { 1.0 } else { dark };
        BattleConfig { mode: Mode::Raid, map, unmarked: true, misty: about.open, whole: true, size_m: about.size_m, bots: about.bots, bots_play: Level::Low, dark, lamps: true, parts: true, dim_rooms: true, ..BattleConfig::field() }
    }
}

impl Raid {
    fn thing_near(&self, at: [f32; 3], may: impl Fn(&Lies) -> bool) -> Option<usize> {
        let far = |l: &Lies| (l.at[0] - at[0]).hypot(l.at[2] - at[2]);
        let near = self.lying.iter().enumerate().filter(|(_, l)| !l.taken && (l.at[1] - at[1]).abs() < 1.6 && far(l) < REACH_M && may(l));
        near.min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|(n, _)| n)
    }
}

/// On the island a match lasts four times as long as a raid, and hunger and thirst come half as fast. Assumed.
pub const SLOWER: f32 = 0.5;
/// What lies in the houses of the island beside guns and rounds: of a hundred roofs so many have one more such thing, drawn so often.
const PANTRIES: u32 = 55;
const MOST_IN_A_HOUSE: u32 = 3;

impl Battle {
    /// He is in the works of a raid, and not on the island: a place with a plan, ways through it and gates.
    pub(super) fn in_works(&self) -> bool {
        self.raid.is_some() && !self.config.mode.is_zone()
    }

    /// His rounds are counted by gun in his kit (fitting.rs). Those of the player with a bag are counted there by their kind as well (rounds.rs).
    pub(super) fn counts_calibres(&self, i: usize) -> bool {
        self.config.calibres() && !(self.is_a_player(i) && self.raid.is_some())
    }

    /// The whole game on the island: everybody has a body of seven parts, the player a bag and kinds of rounds, and food and dressings lie in the houses.
    /// The zone, the plane and all that lay there stay as they are.
    pub(super) fn begins_whole(&mut self, stands: Vec<(Stand, usize)>) {
        // With dice of their own: nothing else lies elsewhere for it.
        let mut dice = Rng::new(self.seed ^ 0x7768_6f6c);
        let mut lying = Vec::new();
        for b in self.blocks.iter().filter(|b| b.solid == super::world::Solid::Roof) {
            for _ in 0..MOST_IN_A_HOUSE {
                if dice.below(100) >= PANTRIES || b.hi[0] - b.lo[0] < 3.0 || b.hi[1] - b.lo[1] < 3.0 {
                    continue;
                }
                let (x, z) = (dice.range_f32(b.lo[0] + 1.2, b.hi[0] - 1.2), dice.range_f32(b.lo[1] + 1.2, b.hi[1] - 1.2));
                let room = [wares::Use::Canteen, wares::Use::Canteen, wares::Use::FirstAid, wares::Use::Lockers][dice.below(4) as usize];
                let gun = [0, 0, 0, 1, 1, 2, 2, 3][dice.below(8) as usize];
                let dealt = room.deals(&mut dice);
                let ware = match of(dealt).sort {
                    Sort::Rounds(kind) => wares::carton(kind, if self.config.parts_fit { gun } else { 0 }),
                    // Nothing is locked here yet.
                    Sort::Key => continue,
                    _ => dealt,
                };
                lying.push(Lies { ware, at: [x, self.lies_at(x, z, self.land.height(x, z) + 0.4), z], found: true, left: wares::whole(ware), taken: false });
            }
        }
        let n = self.fighters.len();
        let (crew, kinds) = self.musters_the_island(&mut dice);
        let (chests, locks) = self.locks_some(stands, crew.home, &mut dice);
        let mut bodies = vec![Body::default(); n];
        for (b, _) in bodies.iter_mut().zip(&crew.roles).filter(|(_, r)| **r == super::crew::Role::Boss) {
            b.limbs.iter_mut().for_each(|l| (l.hp, l.most) = (l.hp * super::crew::TOUGH, l.most * super::crew::TOUGH));
        }
        self.raid = Some(Box::new(Raid {
            stage: Arc::default(), bag: Bag::default(), open: false, chosen: 0, lying, chests, search: None, locks, leaving: 0, at_gate: None, end: None, pouch: Pouch::default(), kinds,
            origins: HashMap::new(), own_loot: HashSet::new(), own_guns: [false; 2], own_worn: [false; 2], crew, bodies: if on_trial("one-health") { Vec::new() } else { bodies },
            treated: 0, quiet: false, fed: on_trial("no-hunger"), walks: vec![Walk::default(); n], searched: 0, dropped: 0,
        }));
    }

    /// Fills the chests and locks some houses, each with its key in two chests near it that are not locked in themselves.
    fn locks_some(&self, stands: Vec<(Stand, usize)>, home: Option<usize>, dice: &mut Rng) -> (Vec<Holds>, Vec<(u32, u8)>) {
        let doors = |h: usize| self.houses[h].openings.iter().filter(|o| !o.window).flat_map(|o| self.leaves(o)).map(|d| d as u32).collect::<Vec<_>>();
        let locked: Vec<bool> = stands.iter().map(|(_, h)| dice.below(100) < super::home_chests::LOCKED && self.houses[*h].storeys > 1 && Some(*h) != home && !on_trial("no-locks") && !doors(*h).is_empty()).collect();
        let mut chests: Vec<Holds> = stands.iter().zip(&locked).map(|((s, _), l)| Holds { stand: *s, left: super::home_chests::fills(s, *l, dice), searched: false }).collect();
        let mut locks = Vec::new();
        for (n, (s, h)) in stands.iter().enumerate().filter(|(n, _)| locked[*n]) {
            let mut open: Vec<usize> = (0..stands.len()).filter(|k| !locked[*k]).collect();
            open.sort_by(|a, b| { let far = |k: usize| (stands[k].0.at[0] - s.at[0]).hypot(stands[k].0.at[2] - s.at[2]); far(*a).total_cmp(&far(*b)) });
            open.truncate(8);
            if open.is_empty() {
                continue;
            }
            let key = [wares::STRONG_KEY, wares::WEST_KEY, wares::EAST_KEY][n % 3];
            for _ in 0..2 {
                chests[open[dice.below(open.len() as u32) as usize]].left.push(key);
            }
            locks.extend(doors(*h).into_iter().map(|d| (d, key)));
        }
        (chests, locks)
    }

    /// The houses whose doors are locked, each once.
    pub(super) fn locked_houses(&self) -> Vec<usize> {
        if self.in_works() {
            return Vec::new();
        }
        let mut all: Vec<usize> = self.raid.iter().flat_map(|r| &r.locks).map(|l| self.door(l.0 as usize).house as usize).collect();
        all.dedup();
        all
    }

    /// Kicked in, the lock of a door of the island is gone, and that of its other leaf.
    pub(super) fn breaks_the_lock(&mut self, d: usize) {
        if self.in_works() {
            return;
        }
        let twin = self.door(d).twin;
        if let Some(r) = self.raid.as_mut() {
            r.locks.retain(|l| l.0 as usize != d && Some(l.0) != twin.map(|t| t as u32));
        }
    }

    /// On the island a gun, a part and armour out of a chest lie there as such, for whoever can use them.
    fn lays_as_such(&mut self, ware: u8, at: [f32; 3]) -> bool {
        match of(ware).sort {
            Sort::Gun(gun) => self.lying.push(Lying { what: Find::Gun(Piece { gun, mag: 0, parts: Parts::default() }), at, taken: false }),
            Sort::Part { slot, kind } => self.lying.push(Lying { what: Find::Part { slot, kind }, at, taken: false }),
            Sort::Armour { vest, level } => {
                let kind = if vest { LootKind::Vest } else { LootKind::Helmet };
                self.lays_kit(kind, Kit::new(kind, level), at);
            }
            _ => return false,
        }
        true
    }

    /// Puts everybody into the works: called once, when the match has been made as every other is.
    pub(super) fn begins_raid(&mut self, plan: Plan) {
        self.wires = Arc::new(super::barbed::of_things(&plan.things, &self.land));
        // None of what belongs to the island: no plane, no cars, nothing under its roofs, and a zone that holds all and stays.
        (self.air, self.descent) = (None, Default::default());
        self.cars.clear();
        self.loot.clear();
        self.lying.clear();
        self.makes.clear();
        self.zone.r = 8.0 * self.config.size_m;
        self.next_zone = self.zone;
        // The clock of the zone is that of the raid.
        (self.phase_left, self.goes_on) = (LASTS as u32 - 1, true);
        if let Some(homes) = self.homes.as_mut().and_then(Arc::get_mut) {
            homes.paint = plan.paint.clone();
            homes.matter = plan.matter.clone();
        }
        let mut dice = Rng::new(self.seed ^ 0x7261_6964);
        let exit = plan.gate().middle();
        let far = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[2] - b[2]);
        // Not beside the gate.
        let mut starts: Vec<[f32; 3]> = plan.starts.clone();
        starts.sort_by(|a, b| far(*b, exit).total_cmp(&far(*a, exit)));
        let start = starts[dice.below(3) as usize];
        let ways = {
            let doors = self.doors.clone();
            (0..doors.len()).for_each(|d| self.sets_door(d, 1.0));
            let ways = Ways::from(self, start);
            self.doors = doors;
            ways
        };
        let locks: Vec<(u32, u8)> = plan.locks.iter().filter_map(|(at, key)| (0..self.doors.len()).find(|d| { let m = self.door(*d).at; (m[1] - at[1]).abs() < 0.1 && far(m, *at) < 0.2 }).map(|d| (d as u32, *key))).collect();
        let mut chests: Vec<Holds> = plan.chests.iter().map(|s| {
            let (least, most) = s.chest.holds();
            Holds { stand: *s, left: (0..least + dice.below(most - least + 1)).map(|_| s.room.deals(&mut dice)).collect(), searched: false }
        }).collect();
        // Every key lies in something that can be searched without it.
        for key in [wares::STRONG_KEY, wares::WEST_KEY, wares::EAST_KEY] {
            let may: Vec<usize> = (0..chests.len()).filter(|n| !matches!(chests[*n].stand.room, wares::Use::Strongroom | wares::Use::Passage) && !chests[*n].left.iter().any(|w| of(*w).sort == Sort::Key)).collect();
            let n = may[dice.below(may.len() as u32) as usize];
            let at = dice.below(chests[n].left.len() as u32 + 1) as usize;
            chests[n].left.insert(at, key);
        }
        let lying: Vec<Lies> = plan.floors.iter().map(|(at, room)| { let ware = room.deals(&mut dice); Lies { ware, at: *at, found: true, left: wares::whole(ware), taken: false } }).collect();
        let mut lying: Vec<Lies> = lying;
        if self.config.parts_fit {
            // Cartons are for the guns that are here, with dice of their own: nothing lies elsewhere for it. Nobody has the long rifle.
            let mut dice = Rng::new(self.seed ^ 0x6361_7274);
            let mut of_a_gun = |ware: &mut u8| if let Sort::Rounds(kind) = of(*ware).sort { *ware = wares::carton(kind, [0, 0, 0, 0, 1, 1, 2, 2, 2][dice.below(9) as usize]); };
            lying.iter_mut().for_each(|l| of_a_gun(&mut l.ware));
            chests.iter_mut().flat_map(|c| &mut c.left).for_each(of_a_gun);
        }
        // Nobody begins shut in behind a door that is locked.
        let shut: Vec<u32> = locks.iter().map(|l| l.0).collect();
        let comes = ways.reach(start, &shut).unwrap_or_else(|| vec![0.0; ways.places.len()]);
        let look = |f: [f32; 3]| (self.config.size_m / 2.0 - f[0]).atan2(self.config.size_m / 2.0 - f[2]);
        for i in 0..self.fighters.len() {
            let at = if i == 0 { start } else {
                let part = plan.parts[(i - 1) % plan.parts.len()];
                let there: Vec<[f32; 3]> = ways.places.iter().enumerate().filter(|(n, _)| comes[*n].is_finite()).map(|p| p.1).filter(|p| part.holds(**p) && far(**p, start) > BEGINS_M && self.blocked([start[0], start[1] + 1.6, start[2]], [p[0], p[1] + 1.2, p[2]])).copied().collect();
                if there.is_empty() { part.middle() } else { there[dice.below(there.len() as u32) as usize] }
            };
            let yaw = if i == 0 { look(at) } else { dice.range_f32(-3.1, 3.1) };
            let f = &mut self.fighters[i];
            (f.x, f.y, f.z, f.yaw, f.goal, f.goal_y) = (at[0], at[1], at[2], yaw, (at[0], at[2]), at[1]);
            f.stays_put();
            let gun = if i == 0 { 0 } else { 2 };
            f.takes_in_hand(Piece { gun, mag: Parts::default().holds(gun), parts: self.config.begins_with(gun).with(RAIL, LAMP) });
            f.spare = 2 * wares::CARTON_HOLDS;
            if i == 0 {
                f.medkits = 1;
                f.puts(LootKind::Vest, Some(Kit::new(LootKind::Vest, 2)));
                f.puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, 2)));
            }
        }
        let mut bag = Bag::default();
        for ware in [CARTON, CARTON, MEDKIT] {
            bag.takes(ware, false, 0.0);
        }
        let (crew, kinds) = self.musters(&mut dice, on_trial("all-weak"), !on_trial("no-boss"));
        let kinds = if on_trial("one-round") { vec![super::rounds::PLAIN; kinds.len()] } else { kinds };
        let locks = if on_trial("no-locks") { Vec::new() } else { locks };
        let walks = vec![Walk::default(); self.fighters.len()];
        self.raid = Some(Box::new(Raid { stage: Arc::new(Stage { plan, ways }), bag, open: false, chosen: 0, lying, chests, search: None, locks, leaving: 0, at_gate: None, end: None, pouch: Pouch::default(), kinds, origins: HashMap::new(), own_loot: HashSet::new(), own_guns: [true, false], own_worn: [true; 2], crew, bodies: if on_trial("one-health") { Vec::new() } else { vec![Body::default(); self.fighters.len()] }, treated: 0, quiet: on_trial("quiet-floors"), fed: on_trial("no-hunger"), walks, searched: 0, dropped: 0 }));
    }

    /// In which of the fighters the player sits. All that is here asks this and no number.
    pub(super) fn seat(&self) -> usize {
        self.me
    }

    pub(super) fn player_mut(&mut self) -> &mut Fighter {
        let me = self.seat();
        &mut self.fighters[me]
    }

    /// What one goes on in a works: the catwalk and its steps are of steel, the upper floor of the offices of wood, all else of concrete. None on the island.
    pub(super) fn floor_of_the_works(&self, at: [f32; 3]) -> Option<Floor> {
        if self.config.mode.is_zone() {
            return None;
        }
        let homes = self.homes.as_ref()?;
        if self.raid.as_ref().is_some_and(|r| r.quiet) {
            return Some(Floor::Concrete);
        }
        // What carries him: the highest of what is under his feet.
        let under = self.ids_around(at[0], at[2], 0.05).filter(|i| { let b = &self.blocks[*i as usize]; b.solid == Solid::Floor && b.y[1] < at[1] + 0.2 && at[0] >= b.lo[0] && at[0] <= b.hi[0] && at[2] >= b.lo[1] && at[2] <= b.hi[1] });
        let top = under.max_by(|a, b| self.blocks[*a as usize].y[1].total_cmp(&self.blocks[*b as usize].y[1]))?;
        let painted = homes.paint.get(&top).and_then(super::maps::floor_of);
        Some(if let Some(floor) = painted { floor } else if self.config.treads && self.blocks[top as usize].y[1] < foundry::GROUND + 0.1 && homes.is_wet(at) { Floor::Puddle } else if self.blocks[top as usize].y[1] > foundry::GROUND + 0.1 { Floor::Wood } else { Floor::Concrete })
    }

    /// The key a door still wants. None: it is not locked.
    pub fn wants_key(&self, d: usize) -> Option<u8> {
        self.raid.as_ref()?.locks.iter().find(|l| l.0 as usize == d).map(|l| l.1)
    }

    /// The doors that are locked for the player with what he has, or for everybody else.
    pub fn locked_for(&self, player: bool) -> Vec<u32> {
        self.raid.iter().flat_map(|r| r.locks.iter().filter(move |l| !player || r.bag.count(l.1) == 0)).map(|l| l.0).collect()
    }

    /// Somebody turns the handle. With the key he unlocks it for good; without it is only heard that he tried.
    pub(super) fn stays_locked(&mut self, i: usize, d: usize) -> bool {
        let Some(key) = self.wants_key(d) else { return false };
        let has = i == self.seat() && self.raid.as_ref().is_some_and(|r| r.bag.count(key) > 0);
        if has {
            self.raid.as_mut().expect("a raid").locks.retain(|l| l.0 as usize != d);
        } else {
            let at = self.door(d).at;
            self.sound(SoundKind::Pin, i, [at[0], at[1] + 1.1, at[2]]);
        }
        !has
    }

    /// Kilograms on the body of the player beside his bag.
    pub fn worn_kg(&self) -> f32 {
        let f = self.player();
        let guns: f32 = [f.piece(), f.kit.other].iter().flatten().map(|p| of(wares::GUN + p.gun % 4).kg + p.parts.0.iter().filter(|k| **k > 0).count() as f32 * of(wares::PART).kg).sum();
        let level = |on: bool, level: u8, first: u8| if on { of(first + level.clamp(1, 3) - 1).kg } else { 0.0 };
        guns + level(f.helmet, f.worn.helmet, wares::HELMET) + level(f.vest, f.worn.vest, wares::VEST)
    }

    /// What somebody has of his health.
    pub fn health_of(&self, i: usize) -> f32 {
        self.fighters[i].health
    }

    /// How fast somebody goes with what he carries, of what he goes without. Only the player of a raid has a bag.
    pub(super) fn burden(&self, i: usize) -> f32 {
        match &self.raid {
            Some(r) if i == self.me => bag::pace(r.bag.kg() + self.worn_kg()),
            _ => 1.0,
        }
    }

    /// The four are of one mind: they neither look for nor shoot at each other. In every other match all are against all.
    pub(super) fn is_foe(&self, i: usize, j: usize) -> bool {
        self.are_foes(i, j) && (!self.in_works() || self.is_a_player(i) != self.is_a_player(j))
    }

    /// What the key takes up where he stands, and whether it goes into the bag. What has room comes before what has not.
    pub(super) fn ware_at_his_feet(&self) -> Option<AtFeet> {
        let (r, me, worn) = (self.raid.as_ref()?, self.player(), self.worn_kg());
        let at = [me.x, me.y, me.z];
        let lies = |n: usize, room: bool| { let l = &r.lying[n]; AtFeet { stow: Stow::Lies(n), ware: l.ware, found: l.found, left: l.left, room } };
        if let Some(n) = r.thing_near(at, |l| r.bag.has_room(l.ware, worn)) {
            return Some(lies(n, true));
        }
        self.stows().map(|a| AtFeet { room: r.bag.has_room(a.ware, worn), ..a }).or_else(|| r.thing_near(at, |_| true).map(|n| lies(n, false)))
    }

    /// A gun, a part, a helmet or a vest at his feet that he has no use for himself: that is goods. None while there is one he would put on or take in hand.
    fn stows(&self) -> Option<AtFeet> {
        let (me, all) = (self.player(), self.at_his_feet(self.seat()));
        // A gun, a part or what is worn comes first. On the island rounds and the like are among it as well, and those are for the bag.
        if all.iter().any(|a| a.2 != Want::Leave && (a.1.is_some() || self.in_works())) {
            return None;
        }
        let found = AtFeet { stow: Stow::Lying(0), ware: 0, found: true, left: 100, room: false };
        if !self.in_works() {
            // On the island rounds, medkits and what is thrown lie there for everybody, and go into his bag as well. Guns and parts are no goods there.
            let goods = |l: &Loot| Some(match l.kind {
                LootKind::Ammo => wares::carton(super::rounds::PLAIN, if self.rounds_have_a_gun() { l.gun } else { 0 }),
                LootKind::Medkit => MEDKIT,
                LootKind::Grenade => wares::GRENADE,
                LootKind::Smoke => wares::SMOKE,
                LootKind::Stun => wares::STUN,
                _ => return None,
            });
            let far = |l: &Loot| (l.x - me.x).hypot(l.z - me.z);
            let near = self.loot.iter().enumerate().filter(|(_, l)| l.in_reach_of(me)).filter_map(|(n, l)| Some((n, goods(l)?, far(l))));
            return near.min_by(|a, b| a.2.total_cmp(&b.2)).map(|(n, ware, _)| AtFeet { stow: Stow::Loot(n), ware, left: wares::whole(ware), ..found });
        }
        if let Some((near, Some(what), _)) = all.first() {
            let ware = ware_of(what)?;
            return match near { Near::Lying(n) => Some(AtFeet { stow: Stow::Lying(*n), ware, found: !self.origin_of(*near).own, ..found }), Near::Loot(n) => Some(AtFeet { stow: Stow::Loot(*n), ware, ..found }) };
        }
        self.loot.iter().enumerate().filter(|(_, l)| l.in_reach_of(me) && !self.wants(self.seat(), l)).find_map(|(n, l)| {
            let (kit, first) = (self.kit_of(l)?, if l.kind == LootKind::Helmet { wares::HELMET } else { wares::VEST });
            Some(AtFeet { stow: Stow::Loot(n), ware: first + kit.level.clamp(1, 3) - 1, left: (kit.part(l.kind) * 100.0).round() as u8, found: !self.raid.as_ref().is_some_and(|r| r.own_loot.contains(&n)), ..found })
        })
    }

    /// What he stands before and has not searched yet.
    pub(super) fn chest_before(&self) -> Option<usize> {
        let (r, me) = (self.raid.as_ref()?, self.player());
        let far = |s: &Stand| (s.before[0] - me.x).hypot(s.before[2] - me.z);
        let faces = |s: &Stand| turn_between(me.yaw, (s.at[0] - me.x).atan2(s.at[2] - me.z)).abs() < 1.0;
        let near = r.chests.iter().enumerate().filter(|(_, c)| !c.searched && (c.stand.before[1] - me.y).abs() < 1.0 && far(&c.stand) < SEARCHES_M && faces(&c.stand));
        near.min_by(|a, b| far(&a.1.stand).total_cmp(&far(&b.1.stand))).map(|(n, _)| n)
    }

    /// The key that takes up, in a raid. False: there is nothing for it to do here, and it goes on to the guns and the doors.
    pub(super) fn raid_takes(&mut self) -> bool {
        if self.raid.is_none() {
            return false;
        }
        if let Some(a) = self.ware_at_his_feet().filter(|a| a.room) {
            let worn = self.worn_kg();
            let r = self.raid.as_mut().expect("a raid");
            r.bag.takes_used(a.ware, a.found, a.left, worn);
            match a.stow {
                Stow::Lies(n) => r.lying[n].taken = true,
                Stow::Loot(n) => self.loot[n].taken = true,
                Stow::Lying(n) => {
                    // What was in it he takes out.
                    let kind = self.origin_of(Near::Lying(n)).kind;
                    let mag = if let Find::Gun(p) = self.lying[n].what { p.mag } else { 0 };
                    self.lying[n].taken = true;
                    self.adds_rounds(kind, mag as i32);
                }
            }
            self.has_more_of(a.ware, 1, a.left);
            self.has_picked();
            return true;
        }
        let Some(chest) = self.chest_before().filter(|_| self.door_before(self.me).is_none()) else { return false };
        let r = self.raid.as_mut().expect("a raid");
        if r.search.is_none_or(|s| s.0 != chest) {
            r.search = Some((chest, 0));
        }
        true
    }

    /// What the hands and the older rules know of something in the bag goes up or down with it.
    /// `left`: how many rounds are in a carton.
    fn has_more_of(&mut self, ware: u8, n: i32, left: u8) {
        let f = self.player_mut();
        let more = |v: &mut u32| *v = (*v as i32 + n).max(0) as u32;
        match of(ware).sort {
            Sort::Rounds(kind) => self.adds_rounds(kind, n * i32::from(left)),
            Sort::Medical { heals: true } => more(&mut f.medkits),
            Sort::Thrown(LootKind::Smoke) => more(&mut f.smokes),
            Sort::Thrown(LootKind::Stun) => more(&mut f.stuns),
            Sort::Thrown(_) => more(&mut f.grenades),
            _ => {}
        }
    }

    /// The keys for the bag, and for what the next magazine is filled with.
    pub(super) fn raid_keys(&mut self, input: &StepInput) {
        if self.raid.is_none() {
            return;
        }
        if self.pressed(input, "b") {
            self.chooses_rounds();
        }
        let (opens, lets_go) = (self.pressed(input, "Tab"), self.pressed(input, "g"));
        let map = self.map_open;
        let r = self.raid.as_mut().expect("a raid");
        r.open ^= opens;
        let n = r.bag.all.len();
        if r.open && !map && n > 0 {
            r.chosen = (r.chosen as i32 - input.scroll).rem_euclid(n as i32) as usize;
        }
        if r.open && lets_go {
            let n = r.chosen;
            self.leaves_behind(n);
        }
    }

    /// The rounds in the carton he would let go: of several the open one.
    fn rounds_in(&self, ware: u8, kind: u8) -> u8 {
        let (cartons, has) = (self.raid.as_ref().map_or(0, |r| r.bag.count(ware)), self.rounds_of(kind));
        if has >= cartons * wares::CARTON_HOLDS { wares::CARTON_HOLDS as u8 } else { has.saturating_sub(cartons.saturating_sub(1) * wares::CARTON_HOLDS) as u8 }
    }

    /// He is about to put on a helmet or a vest: whose it was goes with it, and with what he takes off for it.
    pub(super) fn notes_armour(&mut self, i: usize, n: usize) {
        let (seat, kind, next) = (self.seat(), self.loot[n].kind, self.loot.len());
        let k = match kind { LootKind::Helmet => 0, LootKind::Vest => 1, _ => return };
        let lays = self.fighters[i].wears(kind).is_some_and(|w| w.left > 0.0);
        if let Some(r) = self.raid.as_mut().filter(|_| i == seat) {
            if lays && r.own_worn[k] {
                r.own_loot.insert(next);
            }
            r.own_worn[k] = r.own_loot.contains(&n);
        }
    }

    /// Lets a thing out of the bag fall before his feet.
    pub(super) fn leaves_behind(&mut self, n: usize) {
        let me = self.player();
        let (x, z, y) = (me.x + 0.6 * me.yaw.sin(), me.z + 0.6 * me.yaw.cos(), me.y);
        // Not into the wall he stands at.
        let (x, z) = if self.room_for([x, y, z]) { (x, z) } else { (me.x, me.z) };
        let at = [x, self.lies_at(x, z, y + 0.1), z];
        let Some(p) = self.raid.as_ref().and_then(|r| r.bag.all.get(n)).copied() else { return };
        let left = if let Sort::Rounds(kind) = of(p.ware).sort { self.rounds_in(p.ware, kind) } else { p.left };
        let me = self.seat();
        let r = self.raid.as_mut().expect("a raid");
        r.bag.gives(n);
        // What he was using on himself is out of his hands.
        if r.bodies.get(me).and_then(|b| b.cure).is_some_and(|t| t.ware == p.ware) {
            r.bodies[me].cure = None;
            self.fighters[me].heal_left = 0;
        }
        r.dropped += 1;
        r.chosen = r.chosen.min(r.bag.all.len().saturating_sub(1));
        // Guns, parts and armour lie there as such again; a gun out of the bag is empty and bare.
        match of(p.ware).sort {
            Sort::Gun(_) | Sort::Part { .. } if !p.found => {
                r.origins.insert(self.lying.len(), Origin { own: true, ..Origin::default() });
            }
            Sort::Armour { .. } if !p.found => {
                r.own_loot.insert(self.loot.len());
            }
            _ => {}
        }
        match of(p.ware).sort {
            Sort::Gun(gun) => self.lying.push(Lying { what: Find::Gun(Piece { gun, mag: 0, parts: Parts::default() }), at, taken: false }),
            Sort::Part { slot, kind } => self.lying.push(Lying { what: Find::Part { slot, kind }, at, taken: false }),
            Sort::Armour { vest, level } => {
                let kind = if vest { LootKind::Vest } else { LootKind::Helmet };
                let kit = Kit::new(kind, level);
                self.lays_kit(kind, Kit { left: kit.left * f32::from(p.left) / 100.0, ..kit }, at);
            }
            // An empty carton is nothing.
            _ if left == 0 => {}
            _ => {
                r.lying.push(Lies { ware: p.ware, at, found: p.found, left, taken: false });
                self.has_more_of(p.ware, -1, left);
            }
        }
    }

    /// One step of the raid, after everybody has had his. True: it is over.
    pub(super) fn raid_goes_on(&mut self) -> bool {
        self.bodies_go_on();
        self.crew_goes_on();
        self.what_fell_is_goods();
        self.each_in_his_seat(|b, _| b.pack_goes_on());
        self.raid.as_ref().is_some_and(|r| r.end.is_some())
    }

    fn what_fell_is_goods(&mut self) {
        let Some(mut r) = self.raid.take() else { return };
        let works = !self.config.mode.is_zone();
        // What somebody who fell had with him of these kinds lies there as things for the bag. On the island others have a use for it too.
        for l in self.loot.iter_mut().filter(|l| works && !l.taken) {
            let mut in_it = None;
            let ware = match l.kind {
                // Of the kind he fired himself.
                LootKind::Ammo => {
                    // Who fell, and not one who has not come yet: he may stand right there and is not there at all.
                    let whose = self.fighters.iter().enumerate().filter(|(_, f)| !f.alive && f.fell.is_some()).min_by(|a, b| (a.1.x - l.x).hypot(a.1.z - l.z).total_cmp(&(b.1.x - l.x).hypot(b.1.z - l.z)));
                    in_it = whose.map(|(_, f)| f.spare.min(wares::CARTON_HOLDS) as u8);
                    whose.and_then(|(i, f)| Some(wares::carton(*r.kinds.get(i)?, if self.config.parts_fit { f.gun } else { 0 }))).unwrap_or(CARTON)
                }
                LootKind::Medkit => MEDKIT,
                LootKind::Grenade => wares::GRENADE,
                LootKind::Smoke => wares::SMOKE,
                LootKind::Stun => wares::STUN,
                _ => continue,
            };
            l.taken = true;
            r.lying.push(Lies { ware, at: [l.x, l.y, l.z], found: true, left: in_it.unwrap_or(wares::whole(ware)), taken: false });
        }
        self.raid = Some(r);
    }

    /// One step of what the player does with his bag: what is used up goes out of it, he searches, he stands in a gate.
    fn pack_goes_on(&mut self) {
        let Some(mut r) = self.raid.take() else { return };
        let works = !self.config.mode.is_zone();
        let me = self.player();
        // An empty carton is thrown away, and so is a medkit that was used and a grenade that flew.
        let spare = |kind: u8| if r.pouch.chosen == kind { me.spare } else { r.pouch.others[kind as usize] };
        let cartons = (0..CODES as u8).map(|c| (wares::carton(c % ROUND_KINDS as u8, c / ROUND_KINDS as u8), spare(c).div_ceil(wares::CARTON_HOLDS)));
        for (ware, has) in cartons.chain([(MEDKIT, me.medkits), (wares::GRENADE, me.grenades), (wares::SMOKE, me.smokes), (wares::STUN, me.stuns)]) {
            while r.bag.count(ware) > has && r.bag.uses_up(ware) {}
        }
        r.chosen = r.chosen.min(r.bag.all.len().saturating_sub(1));
        if let Some((n, gone)) = r.search {
            let s = r.chests[n].stand;
            let busy = me.moving || me.flash_left > 0 || me.reload_left > 0 || self.hurt_mark < 2 || me.vault.is_some() || !me.alive;
            r.search = if busy || (s.before[0] - me.x).hypot(s.before[2] - me.z) > SEARCHES_M { None } else { Some((n, gone + 1)) };
            let (opens, each) = s.chest.takes();
            if r.search.is_some() && gone % RUMMAGES == 4 && !r.quiet {
                let me = self.seat();
                self.sound(SoundKind::Search, me, [s.at[0], s.at[1] + 0.6, s.at[2]]);
            }
            if r.search.is_some() && gone + 1 >= opens && (gone + 1 - opens) % each == 0 {
                // One after the other it comes to lie before him.
                if gone + 1 > opens || r.chests[n].left.is_empty() {
                    if let Some(ware) = r.chests[n].left.pop() {
                        let k = r.chests[n].left.len() as f32 - 1.0;
                        let (dx, dz) = (s.before[0] - s.at[0], s.before[2] - s.at[2]);
                        let long = dx.hypot(dz).max(0.1);
                        let (x, z) = (s.before[0] - 0.3 * dx / long + 0.4 * k * dz / long, s.before[2] - 0.3 * dz / long - 0.4 * k * dx / long);
                        let y = self.lies_at(x, z, s.before[1] + 0.1);
                        if works || !self.lays_as_such(ware, [x, y, z]) {
                            r.lying.push(Lies { ware, at: [x, y, z], found: true, left: wares::whole(ware), taken: false });
                        }
                    }
                    if r.chests[n].left.is_empty() {
                        (r.search, r.chests[n].searched) = (None, true);
                        r.searched += 1;
                    }
                }
            }
        }
        let me = self.player();
        let gate = r.stage.plan.exits.iter().position(|e| me.alive && e.area.holds([me.x, me.y, me.z]));
        let opens = gate.is_some_and(|g| r.stage.plan.exits[g].asks.is_none_or(|key| r.bag.count(key) > 0));
        (r.leaving, r.at_gate) = (if opens { r.leaving + 1 } else { 0 }, gate);
        let end = if !works { None } else if !me.alive { Some(End::Dead) } else if r.leaving >= LEAVES { Some(End::Out) } else if self.step >= LASTS { Some(End::Late) } else { None };
        // One of several who falls or leaves ends nothing for the others.
        let alone = self.players() == 1 || end == Some(End::Late) || !(0..self.players()).any(|k| k != self.me && self.fighters[k].alive);
        r.end = r.end.or(end.filter(|_| alone));
        self.raid = Some(r);
    }

    pub fn raid_truth(&self) -> Option<RaidTruth> {
        let r = self.raid.as_ref()?;
        let had = r.bag.worth();
        Some(RaidTruth { end: r.end, s: self.step as f32 / STEPS_PER_S as f32, carried_out: if r.end == Some(End::Out) { had } else { 0 }, had, kg: r.bag.kg(), searched: r.searched, dropped: r.dropped, gate: r.at_gate.filter(|_| r.end == Some(End::Out)), unlocked: r.stage.plan.locks.len().saturating_sub(r.locks.len()) as u32, treated: r.treated, calm: self.felled_calm(), boss: self.boss_fell() })
    }

    /// What one of the four does while he sees nobody: goes from place to place of his part, stands there for a while, and looks where he heard or lost
    /// somebody, if that is not beyond it.
    pub(super) fn keeps_to_his_part(&mut self, i: usize) {
        let Some(raid) = self.raid.as_mut() else { return };
        let stage = raid.stage.clone();
        let mut walk = std::mem::take(&mut raid.walks[i]);
        let (part, locked) = (self.area_of(i), self.locked_for(false));
        let boss = self.follows(i);
        let f = &self.fighters[i];
        let here = [f.x, f.y, f.z];
        // As near to there as his part goes.
        let into = |k: usize, v: f32| v.clamp(part.lo[k] + 0.5, part.hi[k] - 0.5);
        let known = f.mind.known.map(|k| ([into(0, k.at.0), part.y, into(1, k.at.1)], k.step));
        if let Some((at, step)) = known.filter(|k| k.1 > walk.after + 30) {
            // Something may stand just there.
            let about = [(0.0, 0.0), (2.0, 0.0), (0.0, 2.0), (-2.0, 0.0), (0.0, -2.0)].map(|(x, z)| [at[0] + x, at[1], at[2] + z]);
            if let Some(way) = about.into_iter().find_map(|at| stage.ways.way(here, at, &locked)) {
                walk = Walk { way, after: step, ..Walk::default() };
            }
        }
        // Who stays with somebody goes where he is, and does not wait.
        if let Some(way) = boss.filter(|_| walk.way.is_empty() || self.step % 45 == 0).and_then(|to| stage.ways.way(here, to, &locked)) {
            walk = Walk { way, after: walk.after, ..Walk::default() };
        }
        if walk.way.is_empty() {
            if walk.rests > 0 {
                walk.rests -= 1;
                let side = self.fighters[i].turn_side;
                let f = &mut self.fighters[i];
                f.moving = false;
                // Looks about him, to one side and to the other.
                f.yaw += side * 0.02 * ((walk.rests as f32) * 0.05).sin().signum();
            } else {
                walk.rests = 45 + self.rng.below(150);
                for _ in 0..8 {
                    let to = [self.rng.range_f32(part.lo[0], part.hi[0]), part.y, self.rng.range_f32(part.lo[1], part.hi[1])];
                    if let Some(way) = stage.ways.near(to).and_then(|n| stage.ways.way(here, stage.ways.places[n as usize], &locked)) {
                        walk.way = way;
                        break;
                    }
                }
            }
        }
        if let Some(to) = stage.ways.next(&mut walk.way, here) {
            let way = (to[0] - here[0]).atan2(to[2] - here[2]);
            if let Some(way) = self.goes_through_a_door(i, way) {
                let yaw = self.fighters[i].yaw;
                self.fighters[i].yaw += turn_between(yaw, way).clamp(-0.12, 0.12);
                // He does not walk backwards.
                if turn_between(yaw, way).abs() < 1.2 {
                    self.walk(i, way, if known.is_some() || boss.is_some() { GOES_AFTER } else { STROLLS });
                }
            }
            let f = &self.fighters[i];
            walk.stuck = if (f.x - here[0]).hypot(f.z - here[2]) < 0.01 { walk.stuck + 1 } else { 0 };
            if walk.stuck > 60 {
                walk.way.clear();
                walk.stuck = 0;
            }
        }
        self.raid.as_mut().expect("a raid").walks[i] = walk;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::player::read_signs;
    use super::super::Repeat;
    use super::*;

    fn raid(seed: u64) -> Battle {
        let mut b = Battle::new(seed, BattleConfig { bots: 0, ..BattleConfig::raid(0.0) });
        b.third = false;
        b
    }

    fn put(b: &mut Battle, at: [f32; 3], yaw: f32) {
        let f = &mut b.fighters[0];
        (f.x, f.y, f.z, f.yaw, f.moving) = (at[0], at[1], at[2], yaw, false);
        f.stays_put();
    }

    /// Before something with at least so many things in it, looking at it.
    fn before_a_chest(b: &mut Battle, least: usize) -> usize {
        let n = b.raid.as_ref().unwrap().chests.iter().position(|c| c.left.len() >= least).expect("one of them");
        let s = b.raid.as_ref().unwrap().chests[n].stand;
        // Nothing else lies there.
        b.raid.as_mut().unwrap().lying.clear();
        put(b, s.before, (s.at[0] - s.before[0]).atan2(s.at[2] - s.before[2]));
        n
    }

    fn state(b: &Battle) -> &Raid {
        b.raid.as_ref().unwrap()
    }

    fn lay(b: &mut Battle, ware: u8) {
        let me = b.player();
        let at = [me.x, me.y, me.z];
        b.raid.as_mut().unwrap().lying.push(Lies { ware, at, found: true, left: wares::whole(ware), taken: false });
    }

    fn named(name: &str) -> u8 {
        wares::WARES.iter().position(|w| w.name == name).unwrap() as u8
    }

    #[test]
    fn every_other_match_knows_nothing_of_it() {
        let config = BattleConfig::official_close();
        let said = serde_json::to_string(&config).unwrap();
        assert!(!said.contains("mode"), "the records of before are read as they were: {said}");
        assert_eq!(serde_json::from_str::<BattleConfig>(&said).unwrap(), config);
        assert_eq!(config.mode, Mode::Zone);
        let b = Battle::new(3, BattleConfig { bots: 5, size_m: 400.0, like: false, ..config });
        assert!(b.raid.is_none() && b.raid_truth().is_none() && b.is_foe(1, 2) && b.burden(0) == 1.0);
        let raid = BattleConfig::raid(0.0);
        assert_eq!(serde_json::from_str::<BattleConfig>(&serde_json::to_string(&raid).unwrap()).unwrap(), raid);
    }

    /// What the two kinds of match may differ in: how one is won, where, against how many, and at what hour. Everything else is one game (2027-01-01).
    const OWN: [&str; 6] = ["mode", "size_m", "bots", "bots_play", "first_wait_s", "dark"];
    /// Still to be joined: nothing. Whatever is new goes into both.
    const APART: [&str; 0] = [];

    #[test]
    fn a_raid_and_a_match_in_the_field_are_one_game_with_two_endings() {
        let of = |c: BattleConfig| serde_json::to_value(c).unwrap().as_object().unwrap().clone();
        let (raid, field) = (of(BattleConfig::raid(0.0)), of(BattleConfig::field()));
        let apart: Vec<&String> = raid.keys().chain(field.keys()).filter(|k| raid.get(*k) != field.get(*k) && !OWN.contains(&k.as_str()) && !APART.contains(&k.as_str())).collect();
        assert!(apart.is_empty(), "in the one and not in the other: {apart:?}");
    }

    pub fn on_the_island(bots: u32) -> Battle {
        on_an_island(5, 400.0, bots)
    }

    pub fn on_an_island(seed: u64, size_m: f32, bots: u32) -> Battle {
        let mut b = Battle::new(seed, BattleConfig { whole: true, size_m, bots, like: false, drones: false, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b
    }

    #[test]
    fn the_island_has_bodies_hunger_a_bag_and_kinds_of_rounds_too() {
        let mut b = on_the_island(3);
        assert!(b.raid.is_some() && !b.in_works() && b.raid_truth().is_some());
        assert!(b.is_foe(1, 2), "on the island all are against all");
        let lying = &b.raid.as_ref().unwrap().lying;
        assert!(lying.iter().any(|l| matches!(of(l.ware).sort, Sort::Meal { .. })) && lying.iter().all(|l| of(l.ware).sort != Sort::Key), "{} things", lying.len());
        // Somebody hit in the leg has a leg that is hurt, and the whole of him is what his parts are.
        let (at, whole) = ([b.fighters[1].x, b.fighters[1].y + 0.3, b.fighters[1].z], b.fighters[1].health);
        let harm = b.body_takes(1, at, None, 30.0, None);
        assert!(harm > 0.0 && harm < whole);
        // Hunger comes, and half as fast as in a raid.
        let began = b.raid.as_ref().unwrap().bodies[0].meters;
        (0..3).for_each(|i| b.fighters[i + 1].alive = false);
        b.clear_field();
        b.loot.clear();
        b.raid.as_mut().unwrap().lying.clear();
        b.stand(0, (200.0, 200.0), 0);
        b.fighters[0].stays_put();
        (0..6).for_each(|_| { b.act_unseen(&[StepInput::wait(10 * STEPS_PER_S)]).unwrap(); });
        let now = b.raid.as_ref().unwrap().bodies[0].meters;
        assert!((began[0] - now[0] - 2.4 * SLOWER).abs() < 0.1 && !b.over(), "{began:?} {now:?}");
        // Rounds that lie there for everybody go into his bag, by their gun, and from there into the magazine.
        let me = b.player().clone();
        b.loot.push(Loot { kind: LootKind::Ammo, x: me.x, y: me.y, z: me.z, taken: false, gun: 1 });
        b.act_unseen(&[StepInput::hold(&["f"], 1)]).unwrap();
        let carton = wares::carton(super::super::rounds::PLAIN, 1);
        assert!(b.loot[0].taken && b.raid.as_ref().unwrap().bag.count(carton) == 1 && b.rounds_for_each() == Some([0, 30, 0, 0]), "{:?}", b.rounds_for_each());
        b.lying.push(Lying { what: Find::Gun(Piece { gun: 1, mag: 0, parts: Parts::default() }), at: [me.x, me.y, me.z], taken: false });
        b.act_unseen(&[StepInput::wait(1), StepInput::hold(&["f"], 1), StepInput::wait(40), StepInput::hold(&["r"], 1), StepInput::wait(150)]).unwrap();
        assert_eq!((b.player().armed, b.player().gun, b.player().mag, b.player().spare), (true, 1, 30, 0));
        assert_eq!(b.raid.as_ref().unwrap().bag.count(carton), 0, "an empty carton is thrown away");
    }

    #[test]
    fn of_two_on_one_side_each_has_a_bag_a_body_and_rounds_of_his_own() {
        let mut b = on_the_island(4);
        b.clear_field();
        b.loot.clear();
        b.raid.as_mut().unwrap().lying.clear();
        b.stand(0, (200.0, 200.0), 0);
        b.seats_for(2);
        (2..5).for_each(|i| b.fighters[i].alive = false);
        let wait = |b: &mut Battle, keys: [&[&str]; 2], n: u32| {
            let mut heard = vec![Vec::new(); 2];
            b.step_together(&keys.map(|k| StepInput::hold(k, 1)), &mut heard).unwrap();
            for _ in 0..n {
                b.step_together(&[StepInput::wait(1), StepInput::wait(1)], &mut heard).unwrap();
            }
        };
        // At the feet of the second lie a dressing and rounds for the second kind of gun; the first takes nothing.
        let at = { let f = &b.fighters[1]; [f.x, f.y, f.z] };
        let carton = wares::carton(super::super::rounds::PLAIN, 1);
        for ware in [wares::DRESSING, carton] {
            b.raid.as_mut().unwrap().lying.push(Lies { ware, at, found: true, left: wares::whole(ware), taken: false });
        }
        wait(&mut b, [&[], &["f"]], 2);
        wait(&mut b, [&[], &["f"]], 2);
        let of = |b: &mut Battle, k: usize| { b.sits(k); let got = (b.raid.as_ref().unwrap().bag.count(wares::DRESSING), b.raid.as_ref().unwrap().bag.count(carton), b.rounds_for_each()); b.sits(0); got };
        assert_eq!((of(&mut b, 0), of(&mut b, 1)), ((0, 0, Some([0; 4])), (1, 1, Some([0, 30, 0, 0]))));
        // Both bleed: each has only what is in his own bag.
        (0..2).for_each(|k| b.raid.as_mut().unwrap().bodies[k].limbs[2].bleeds = 1);
        wait(&mut b, [&["7"], &["7"]], 400);
        let r = b.raid.as_ref().unwrap();
        assert_eq!([r.bodies[0].limbs[2].bleeds, r.bodies[1].limbs[2].bleeds], [1, 0]);
        // Both get hungry, and the fall of one ends nothing for the other.
        assert!(r.bodies[0].meters[0] < 62.0 && r.bodies[1].meters[0] < 62.0 && r.bodies[2].meters[0] == 62.0);
        b.fall(1, super::super::world::DeathCause::Shot);
        wait(&mut b, [&[], &[]], 3);
        assert!(!b.over() && b.raid.as_ref().unwrap().bodies.len() == 5);
    }

    #[test]
    fn on_the_island_too_some_want_no_quarrel_and_a_boss_holds_the_largest_house() {
        let (mut all, mut calm, mut bosses) = (0, 0, 0);
        for seed in 0..6 {
            let mut b = Battle::new(seed, BattleConfig { whole: true, size_m: 800.0, bots: 40, like: false, drones: false, ..BattleConfig::field() });
            (b.config.like, b.goes_on) = (true, true);
            let crew = b.raid.as_ref().unwrap().crew.clone();
            (all, calm) = (all + 40, calm + crew.calm.iter().filter(|c| **c).count());
            let him = crew.roles.iter().position(|r| *r == super::super::crew::Role::Boss);
            let Some((him, home)) = him.zip(crew.home) else { continue };
            bosses += 1;
            let h = b.houses[home].clone();
            let about = |b: &Battle, i: usize| { let f = &b.fighters[i]; f.x > h.lo[0] - 12.0 && f.x < h.hi[0] + 12.0 && f.z > h.lo[1] - 12.0 && f.z < h.hi[1] + 12.0 };
            let his: Vec<usize> = (1..41).filter(|i| matches!(crew.roles[*i], super::super::crew::Role::Boss | super::super::crew::Role::Mate)).collect();
            assert!(his.len() > 1 && his.iter().all(|i| about(&b, *i) && b.fighters[*i].armed && !crew.calm[*i]) && !b.is_foe(his[0], his[1]) && b.is_foe(his[0], 0));
            assert!(b.raid.as_ref().unwrap().bodies[him].sum() > 600.0);
            // They stay there as long as nothing happens, and who wants no quarrel puts on neither helmet nor vest.
            b.stand(0, (2.0, 2.0), 0);
            (1..41).filter(|i| !his.contains(i) && !crew.calm[*i]).for_each(|i| b.fighters[i].alive = false);
            for _ in 0..12 {
                b.act_unseen(&[StepInput::wait(300)]).unwrap();
            }
            assert!(his.iter().all(|i| !b.fighters[*i].alive || about(&b, *i)), "seed {seed}");
            assert!((1..41).all(|i| !crew.calm[i] || !b.fighters[i].vest && !b.fighters[i].helmet && !b.means_harm(i)), "seed {seed}");
            // What he fired lies there as what it is.
            let was = b.raid.as_ref().unwrap().lying.len();
            if b.fighters[him].alive {
                b.fall(him, super::super::world::DeathCause::Shot);
                assert!(b.raid.as_ref().unwrap().lying[was..].iter().any(|l| of(l.ware).sort == Sort::Rounds(super::super::rounds::code(super::super::rounds::HARD, 1))));
            }
        }
        assert!(bosses >= 5 && (0.05..0.2).contains(&(calm as f32 / all as f32)), "{bosses} bosses, {calm} of {all} calm");
    }

    #[test]
    fn who_bleeds_on_the_island_dresses_it_with_what_he_found() {
        let mut b = on_the_island(1);
        b.clear_field();
        b.stand(0, (200.0, 200.0), 0);
        b.raid.as_mut().unwrap().bodies[0].limbs[2].bleeds = 1;
        b.raid.as_mut().unwrap().bag.takes(wares::DRESSING, true, 0.0);
        b.act_unseen(&[StepInput::wait(60)]).unwrap();
        let bled = b.player().health;
        assert!(bled < 100.0);
        b.act_unseen(&[StepInput::hold(&["7"], 1), StepInput::wait(250)]).unwrap();
        b.act_unseen(&[StepInput::wait(250)]).unwrap();
        let r = b.raid.as_ref().unwrap();
        assert!(r.bodies[0].limbs[2].bleeds == 0 && r.treated == 1, "{:?} treated {}", r.bodies[0].limbs[2], r.treated);
    }

    #[test]
    fn the_clock_runs_out_and_who_is_still_there_has_nothing() {
        let mut b = raid(1);
        lay(&mut b, named("platinum wire"));
        b.act_unseen(&[StepInput::hold(&["f"], 1)]).unwrap();
        b.act_unseen(&[StepInput::wait(300)]).unwrap();
        let left = LASTS_S - 11;
        assert_eq!(read_signs(&b.frame()).clock, Some((left + 1, false)));
        while !b.over() {
            b.act_unseen(&[StepInput::wait(100)]).unwrap();
        }
        let t = b.raid_truth().unwrap();
        assert_eq!((t.end, b.step, t.carried_out, t.had), (Some(End::Late), LASTS, 0, 650));
    }

    #[test]
    fn it_takes_seconds_to_leave_and_a_step_out_of_the_gate_begins_them_anew() {
        let mut b = raid(2);
        lay(&mut b, named("platinum wire"));
        b.act_unseen(&[StepInput::hold(&["f"], 1)]).unwrap();
        let gate = state(&b).stage.plan.gate();
        let outside = [gate.middle()[0], gate.y, if gate.middle()[2] > 64.0 { gate.lo[1] - 1.0 } else { gate.hi[1] + 1.0 }];
        put(&mut b, gate.middle(), 0.0);
        b.act_unseen(&[StepInput::wait(LEAVES - 1)]).unwrap();
        assert!(!b.over() && state(&b).leaving == LEAVES - 1);
        put(&mut b, outside, 0.0);
        b.act_unseen(&[StepInput::wait(1)]).unwrap();
        assert_eq!(state(&b).leaving, 0);
        put(&mut b, gate.middle(), 0.0);
        b.act_unseen(&[StepInput::wait(LEAVES - 1)]).unwrap();
        assert!(!b.over());
        b.act_unseen(&[StepInput::wait(1)]).unwrap();
        let t = b.raid_truth().unwrap();
        assert!(b.over() && t.end == Some(End::Out) && t.carried_out == 650, "{t:?}");
    }

    #[test]
    fn who_dies_loses_what_he_had() {
        let mut b = Battle::new(2, BattleConfig::raid(0.0));
        lay(&mut b, named("platinum wire"));
        b.act_unseen(&[StepInput::hold(&["f"], 1)]).unwrap();
        // Also in the gate, a step before he would be out.
        let gate = state(&b).stage.plan.gate().middle();
        put(&mut b, gate, 0.0);
        b.raid.as_mut().unwrap().leaving = LEAVES - 1;
        b.hurt(0, 1, 500.0);
        b.act_unseen(&[StepInput::wait(1)]).unwrap();
        let t = b.raid_truth().unwrap();
        assert!(b.over() && t.end == Some(End::Dead) && t.carried_out == 0 && t.had == 650, "{t:?}");
    }

    #[test]
    fn a_search_takes_its_time_shows_one_thing_after_the_other_and_a_step_breaks_it_off() {
        let mut b = raid(4);
        let n = before_a_chest(&mut b, 3);
        let (opens, each) = state(&b).chests[n].stand.chest.takes();
        let things = state(&b).chests[n].left.clone();
        assert_eq!(b.chest_before(), Some(n));
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(opens - 1)]).unwrap();
        assert!(state(&b).lying.is_empty(), "open, and nothing found yet");
        b.act_unseen(&[StepInput::wait(each)]).unwrap();
        assert_eq!(state(&b).lying.len(), 1);
        // Away and back: what was found lies there, the rest is still in it.
        b.act_unseen(&[StepInput::hold(&["a"], 2), StepInput::hold(&["d"], 2)]).unwrap();
        assert!(state(&b).search.is_none() && !state(&b).chests[n].searched);
        b.act_unseen(&[StepInput::wait(300)]).unwrap();
        assert_eq!(state(&b).lying.len(), 1, "nobody searches it");
        let s = state(&b).chests[n].stand;
        // His hands are free for it once what lies there is gone.
        b.raid.as_mut().unwrap().lying[0].taken = true;
        put(&mut b, s.before, (s.at[0] - s.before[0]).atan2(s.at[2] - s.before[2]));
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(opens + 2 * each)]).unwrap();
        let r = state(&b);
        assert!(r.chests[n].searched && b.chest_before().is_none() && b.raid_truth().unwrap().searched == 1);
        let mut found: Vec<u8> = r.lying.iter().map(|l| l.ware).collect();
        found.reverse();
        assert_eq!(found, things);
        assert!(r.lying.iter().all(|l| (l.at[0] - s.before[0]).hypot(l.at[2] - s.before[2]) < REACH_M && (l.at[1] - s.before[1]).abs() < 0.05));
    }

    #[test]
    fn who_is_hit_or_fires_does_not_go_on_searching() {
        let mut b = raid(4);
        before_a_chest(&mut b, 2);
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(5)]).unwrap();
        assert!(state(&b).search.is_some());
        b.act_unseen(&[StepInput { buttons: vec!["0".into()], ..StepInput::default() }]).unwrap();
        assert!(state(&b).search.is_none());
        b.act_unseen(&[StepInput::wait(5), StepInput::hold(&["f"], 1), StepInput::wait(5)]).unwrap();
        assert!(state(&b).search.is_some());
        b.hurt(0, 0, 5.0);
        b.act_unseen(&[StepInput::wait(1)]).unwrap();
        assert!(state(&b).search.is_none());
    }

    #[test]
    fn he_takes_up_what_has_room_and_lets_go_what_he_chooses() {
        let mut b = raid(5);
        b.raid.as_mut().unwrap().lying.clear();
        let (motor, lens) = (named("motor"), named("lens in its case"));
        let mut n = 0;
        while { lay(&mut b, motor); b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(1)]).unwrap(); state(&b).lying.last().unwrap().taken } {
            n += 1;
        }
        // Not even the room: what is worn weighs too.
        assert!(n == 2 && state(&b).bag.kg() + b.worn_kg() + 11.0 > bag::MOST_KG && state(&b).bag.free() >= 6, "{n} motors");
        // Something light beside it is taken all the same.
        lay(&mut b, lens);
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(1)]).unwrap();
        assert_eq!((state(&b).bag.count(lens), state(&b).bag.worth()), (1, 2 * 380 + 420));
        // The bag shut, the key does nothing; open, the wheel goes through it.
        b.act_unseen(&[StepInput::hold(&["g"], 1), StepInput::wait(1)]).unwrap();
        assert_eq!(state(&b).bag.count(motor), 2);
        b.act_unseen(&[StepInput::hold(&["Tab"], 1), StepInput::wait(1)]).unwrap();
        for _ in 0..state(&b).bag.all.len() {
            if state(&b).bag.all[state(&b).chosen].ware != motor {
                b.act_unseen(&[StepInput { scroll: -1, ..StepInput::default() }]).unwrap();
            }
        }
        b.act_unseen(&[StepInput::hold(&["g"], 1), StepInput::wait(1)]).unwrap();
        let r = state(&b);
        assert!(r.bag.count(motor) == 1 && r.lying.iter().filter(|l| l.ware == motor && !l.taken).count() == 2 && b.raid_truth().unwrap().dropped == 1);
    }

    #[test]
    fn what_he_carries_slows_him() {
        let goes = |more: u32| {
            let mut b = raid(6);
            let mid = state(&b).stage.plan.rooms[0].1.middle();
            put(&mut b, [mid[0] - 12.0, mid[1], mid[2] - 0.6], std::f32::consts::FRAC_PI_2);
            b.raid.as_mut().unwrap().chests.clear();
            (0..more).for_each(|_| assert!(b.raid.as_mut().unwrap().bag.takes(named("motor"), true, 0.0)));
            b.act_unseen(&[StepInput::hold(&["w"], 45)]).unwrap();
            b.truth().walked_m
        };
        let (free, laden) = (goes(0), goes(2));
        assert!(free > 5.0 && laden < free * 0.75 && laden > free * 0.5, "{free} and {laden}");
    }

    #[test]
    fn cartons_and_medkits_are_what_the_guns_and_wounds_use_up() {
        let mut b = raid(7);
        b.raid.as_mut().unwrap().lying.clear();
        assert_eq!((state(&b).bag.count(CARTON), b.player().spare, state(&b).bag.count(MEDKIT), b.player().medkits), (2, 60, 1, 1));
        lay(&mut b, CARTON);
        b.act_unseen(&[StepInput::hold(&["f"], 1)]).unwrap();
        lay(&mut b, MEDKIT);
        b.act_unseen(&[StepInput::wait(1), StepInput::hold(&["f"], 1)]).unwrap();
        assert_eq!((state(&b).bag.count(CARTON), b.player().spare, state(&b).bag.count(MEDKIT), b.player().medkits), (3, 90, 2, 2));
        b.fighters[0].mag = 0;
        b.raid.as_mut().unwrap().bodies[0].limbs[1].hp = 10.0;
        b.act_unseen(&[StepInput::hold(&["r"], 1), StepInput::wait(120), StepInput::hold(&["7"], 1), StepInput::wait(178)]).unwrap();
        b.act_unseen(&[StepInput::wait(20)]).unwrap();
        assert!(state(&b).bodies[0].limbs[1].hp == 60.0 && b.player().mag == 30);
        // The kit is opened; when nothing is left in it, it is thrown away.
        assert_eq!((state(&b).bag.count(CARTON), state(&b).bag.count(MEDKIT)), (2, 2));
        b.player_mut().medkits -= 1;
        b.act_unseen(&[StepInput::wait(1)]).unwrap();
        assert_eq!(state(&b).bag.count(MEDKIT), 1);
        // What was found stays the last.
        assert!(state(&b).bag.all.iter().any(|p| p.ware == MEDKIT && p.found));
        let n = state(&b).bag.all.iter().position(|p| p.ware == CARTON).unwrap();
        b.leaves_behind(n);
        assert_eq!(b.player().spare, 30);
    }

    #[test]
    fn a_carton_that_is_let_go_holds_what_was_in_it_and_no_more() {
        let mut b = raid(7);
        b.raid.as_mut().unwrap().lying.clear();
        // 45 rounds in two cartons: the open one has 15.
        b.player_mut().spare = 45;
        let carton = |b: &Battle| state(b).bag.all.iter().position(|p| p.ware == CARTON).unwrap();
        for _ in 0..3 {
            let n = carton(&b);
            b.leaves_behind(n);
            assert_eq!((b.player().spare, state(&b).lying.last().unwrap().left), (30, 15));
            b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(1)]).unwrap();
            assert_eq!((b.player().spare, state(&b).bag.count(CARTON)), (45, 2), "taken up again");
        }
        // And who fell with seven leaves seven.
        let mut b = Battle::new(8, BattleConfig::raid(0.0));
        b.raid.as_mut().unwrap().lying.clear();
        b.fighters[1].spare = 7;
        b.hurt(1, 0, 500.0);
        b.act_unseen(&[StepInput::wait(1)]).unwrap();
        assert!(state(&b).lying.iter().any(|l| matches!(of(l.ware).sort, Sort::Rounds(_)) && l.left == 7));
    }

    #[test]
    fn who_lets_go_of_what_he_uses_on_himself_is_not_healed_by_it() {
        let mut b = raid(7);
        b.raid.as_mut().unwrap().lying.clear();
        b.raid.as_mut().unwrap().bodies[0].limbs[1].hp = 10.0;
        b.act_unseen(&[StepInput::hold(&["7"], 1), StepInput::wait(20)]).unwrap();
        assert!(state(&b).bodies[0].cure.is_some());
        let n = state(&b).bag.all.iter().position(|p| p.ware == MEDKIT).unwrap();
        b.leaves_behind(n);
        assert!(state(&b).bodies[0].cure.is_none() && b.player().heal_left == 0);
        b.act_unseen(&[StepInput::wait(120)]).unwrap();
        assert!(state(&b).bodies[0].limbs[1].hp == 10.0 && b.player().medkits == 0);
    }

    #[test]
    fn what_he_brought_along_is_nothing_he_found() {
        let mut b = raid(6);
        b.raid.as_mut().unwrap().lying.clear();
        b.raid.as_mut().unwrap().chests.clear();
        let press = |b: &mut Battle, key: &str| { b.act_unseen(&[StepInput::hold(&[key], 1), StepInput::wait(1)]).unwrap(); };
        let at = { let me = b.player(); [me.x, me.y, me.z] };
        b.fighters[0].spare = 200;
        // Better ones lie there: he changes, and stows what he came with.
        b.lays_kit(LootKind::Vest, Kit::new(LootKind::Vest, 3), at);
        b.lays_kit(LootKind::Helmet, Kit::new(LootKind::Helmet, 3), at);
        (0..4).for_each(|_| press(&mut b, "f"));
        assert_eq!((b.player().worn.vest, b.player().worn.helmet), (3, 3));
        assert_eq!((state(&b).bag.count(wares::VEST + 1), state(&b).bag.count(wares::HELMET + 1), state(&b).bag.worth()), (1, 1, 0));
        let mut b = raid(6);
        b.raid.as_mut().unwrap().lying.clear();
        b.raid.as_mut().unwrap().chests.clear();
        b.fighters[0].spare = 200;
        let old = b.player().piece().unwrap();
        b.drops(0, Find::Gun(old));
        b.lying.last_mut().unwrap().at = at;
        // Two others he has by now.
        b.player_mut().kit.other = Some(old);
        press(&mut b, "f");
        let n = state(&b).bag.all.iter().position(|p| p.ware == wares::GUN).expect("stowed");
        assert_eq!((state(&b).bag.all[n].found, state(&b).bag.worth()), (false, 0));
        // Out of the bag and in again it is his still.
        b.leaves_behind(n);
        press(&mut b, "f");
        assert_eq!(state(&b).bag.worth(), 0);
    }

    #[test]
    fn nobody_begins_shut_in_behind_a_locked_door() {
        for seed in 0..40 {
            let b = Battle::new(seed, BattleConfig::raid(0.0));
            let r = state(&b);
            let reach = r.stage.ways.reach(r.stage.plan.gate().middle(), &b.locked_for(false)).unwrap();
            for f in b.fighters.iter().filter(|f| f.alive) {
                let n = r.stage.ways.near([f.x, f.y, f.z]).unwrap();
                assert!(reach[n as usize].is_finite(), "seed {seed}: at {},{},{}", f.x, f.y, f.z);
            }
        }
    }

    #[test]
    fn who_falls_leaves_his_rounds_as_things_for_the_bag() {
        let mut b = Battle::new(8, BattleConfig::raid(0.0));
        b.raid.as_mut().unwrap().lying.clear();
        b.hurt(1, 0, 500.0);
        b.act_unseen(&[StepInput::wait(1)]).unwrap();
        let f = &b.fighters[1];
        // Of his kind, and for his gun.
        let carton = wares::carton(state(&b).kinds[1], f.gun);
        assert!(state(&b).lying.iter().any(|l| l.ware == carton && !l.taken && (l.at[0] - f.x).hypot(l.at[2] - f.z) < 1.0));
        assert!(b.loot.iter().all(|l| l.taken || l.kind != LootKind::Ammo) && b.lying.iter().any(|l| !l.taken), "and his gun as ever");
        assert!(!b.over(), "it goes on when others fall");
    }

    #[test]
    fn the_four_keep_to_their_parts_go_about_there_and_leave_each_other_alone() {
        (0..6u64).for_each(|seed| {
            let mut b = Battle::new(seed, BattleConfig::raid(0.0));
            let parts = state(&b).stage.plan.parts.clone();
            // The player lies where none of them goes.
            let mid = state(&b).stage.plan.rooms[0].1.middle();
            put(&mut b, mid, 0.0);
            let mut went = [0.0f32; 5];
            let mut was: Vec<(f32, f32)> = b.fighters.iter().map(|f| (f.x, f.z)).collect();
            for _ in 0..90 {
                b.act_unseen(&[StepInput::wait(30)]).unwrap();
                for i in 1..5 {
                    let (f, p) = (&b.fighters[i], &parts[i - 1]);
                    assert!((f.y - p.y).abs() < 0.3 && f.x > p.lo[0] - 3.0 && f.x < p.hi[0] + 3.0 && f.z > p.lo[1] - 3.0 && f.z < p.hi[1] + 3.0, "seed {seed}: {i} at {},{},{}", f.x, f.y, f.z);
                    went[i] += (f.x - was[i].0).hypot(f.z - was[i].1);
                    was[i] = (f.x, f.z);
                }
            }
            assert!(b.fighters[1..5].iter().all(|f| f.health == 100.0) && went[1..].iter().all(|w| *w > 20.0), "seed {seed}: {went:?}");
        });
    }

    #[test]
    fn they_fight_whoever_comes_and_go_to_see_what_they_hear() {
        let mut fell = 0;
        for seed in 0..6 {
            let mut b = Battle::new(seed, BattleConfig::raid(0.0));
            // In the middle of the first part, and he does nothing.
            let part = state(&b).stage.plan.parts[0];
            let there: Vec<[f32; 3]> = state(&b).stage.ways.places.iter().filter(|p| part.holds(**p)).copied().collect();
            put(&mut b, there[there.len() / 2], 0.0);
            for _ in 0..12 {
                if !b.over() {
                    b.act_unseen(&[StepInput::wait(300)]).unwrap();
                }
            }
            fell += u32::from(!b.player().alive);
        }
        assert!(fell >= 4, "{fell} of 6");
        // Shots at the other end of his part, where he sees nobody: he comes.
        let nearest: Vec<(f32, f32)> = (0..8).map(|seed| {
            let mut b = Battle::new(seed, BattleConfig::raid(0.0));
            let mid = state(&b).stage.plan.rooms[0].1.middle();
            put(&mut b, mid, 0.0);
            let part = state(&b).stage.plan.parts[1];
            let far = |b: &Battle, at: [f32; 3]| (b.fighters[2].x - at[0]).hypot(b.fighters[2].z - at[2]);
            let at = *state(&b).stage.ways.places.iter().filter(|p| part.holds(**p)).max_by(|p, q| far(&b, **p).total_cmp(&far(&b, **q))).unwrap();
            let (before, mut nearest) = (far(&b, at), f32::INFINITY);
            for _ in 0..20 {
                b.sound(SoundKind::Shot, 0, [at[0], at[1] + 1.4, at[2]]);
                b.act_unseen(&[StepInput::wait(30)]).unwrap();
                nearest = nearest.min(far(&b, at));
            }
            (before, nearest)
        }).collect();
        // He hears a direction only roughly, and has twenty seconds. Without going there he is no nearer than four fifths of the way.
        let sum = |of: fn(&(f32, f32)) -> f32| nearest.iter().map(of).sum::<f32>();
        assert!(sum(|n| n.1) < 0.5 * sum(|n| n.0), "{nearest:?}");
    }

    #[test]
    fn steps_sound_by_the_floor_and_steel_is_heard_farther_and_so_is_a_search() {
        let mut b = raid(3);
        let plan = state(&b).stage.plan.clone();
        let steel = *b.raid.as_ref().unwrap().stage.ways.places.iter().find(|p| p[1] == foundry::ABOVE && !plan.parts[2].holds(**p) && plan.parts[2].lo[0] - 3.0 < p[0] && (p[0] - plan.parts[2].hi[0]).abs() > 4.0 && (p[0] - plan.parts[2].lo[0]).abs() > 4.0).unwrap();
        let on = |p: [f32; 3]| b.floor_of_the_works([p[0], p[1] + 0.05, p[2]]);
        assert_eq!([on(steel), on(plan.parts[2].middle()), on(plan.starts[0]), on(plan.rooms[0].1.middle())], [Some(Floor::Steel), Some(Floor::Wood), Some(Floor::Concrete), Some(Floor::Concrete)]);
        assert_eq!(Battle::new(3, BattleConfig { bots: 1, size_m: 400.0, like: false, ..BattleConfig::official_close() }).floor_of_the_works([200.0, 3.0, 200.0]), None);
        // As far as somebody who runs on it is heard at all.
        let heard = |at: [f32; 3], floor: Floor, far: f32| {
            let mut m = super::super::sound::Mixer::new(1, 0);
            m.make_with(SoundKind::Run, 1, at, 1, 0, floor);
            let mut out = Vec::new();
            (1..=30).for_each(|s| m.step(s, [at[0] + far, at[1], at[2]], 0.0, &|_| false, &mut out));
            m.heard.len()
        };
        assert_eq!([heard(steel, Floor::Steel, 70.0), heard(steel, Floor::Concrete, 70.0), heard(steel, Floor::Concrete, 25.0)], [1, 0, 1]);
        // The bots are told the same.
        put(&mut b, steel, 0.0);
        // It takes him a second to run.
        b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 30)]).unwrap();
        assert!(b.noises.iter().any(|n| n.kind == SoundKind::Run && n.carries > 1.5), "{:?}", b.noises);
        before_a_chest(&mut b, 2);
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(30)]).unwrap();
        assert!(b.noises.iter().filter(|n| n.kind == SoundKind::Search).count() >= 1);
    }

    #[test]
    fn who_knows_how_hides_behind_what_stands_on_his_own_floor() {
        for seed in 0..4 {
            let mut b = Battle::new(seed, BattleConfig { bots: 1, bots_play: Level::High, ..BattleConfig::raid(0.0) });
            let part = state(&b).stage.plan.parts[0];
            let there: Vec<[f32; 3]> = state(&b).stage.ways.places.iter().filter(|p| part.holds(**p)).copied().collect();
            let (mut found, mut asked) = (0, 0);
            for k in 0..12 {
                let (p, from) = (there[there.len() * (2 * k + 1) / 24], there[there.len() * (2 * ((k + 5) % 12) + 1) / 24]);
                if b.blocked([from[0], from[1] + 1.6, from[2]], [p[0], p[1] + 1.33, p[2]]) {
                    continue;
                }
                asked += 1;
                if let Some(to) = b.nearest_cover_on((p[0], p[2]), (from[0], from[2]), p[1], 22.0) {
                    found += 1;
                    assert!(b.room_for([to.0, p[1], to.1]) && b.blocked([from[0], from[1] + 1.6, from[2]], [to.0, p[1] + 1.33, to.1]), "seed {seed}: {to:?}");
                }
            }
            assert!(found * 2 > asked, "seed {seed}: {found} of {asked}");
            b.fighters[1].y = foundry::ABOVE;
            assert_eq!(b.stands_at((part.middle()[0], part.middle()[2]), foundry::GROUND), foundry::GROUND);
        }
    }

    #[test]
    fn a_locked_door_opens_to_its_key_alone_and_neither_to_a_boot_nor_to_a_bot() {
        for seed in 0..6 {
            let mut b = raid(seed);
            let r = state(&b);
            assert_eq!(r.locks.len(), 2, "seed {seed}: the strongroom has two doors");
            // Without its key nothing in there can be come to; every key can.
            let gate = r.stage.plan.gate().middle();
            let reach = r.stage.ways.reach(gate, &b.locked_for(true)).unwrap();
            let comes = |p: [f32; 3]| r.stage.ways.near(p).is_some_and(|n| reach[n as usize].is_finite());
            for c in &r.chests {
                assert_eq!(comes(c.stand.before), c.stand.room != wares::Use::Strongroom, "seed {seed}: {:?}", c.stand);
            }
            for key in [wares::STRONG_KEY, wares::WEST_KEY, wares::EAST_KEY] {
                assert_eq!(r.chests.iter().filter(|c| c.stand.room != wares::Use::Strongroom).map(|c| c.left.iter().filter(|w| **w == key).count()).sum::<usize>(), 1, "seed {seed}");
            }
            let d = r.locks[(seed % 2) as usize].0 as usize;
            b.raid.as_mut().unwrap().lying.clear();
            b.raid.as_mut().unwrap().chests.clear();
            let door = *b.door(d);
            let to = |b: &mut Battle| put(b, [door.at[0] + 1.1 * door.out.sin(), door.at[1], door.at[2] + 1.1 * door.out.cos()], door.out + std::f32::consts::PI);
            to(&mut b);
            for keys in [vec!["f"], vec!["f", "LeftShift"], vec!["f", "LeftShift"]] {
                b.act_unseen(&[StepInput::hold(&keys, 1), StepInput::wait(40)]).unwrap();
            }
            assert!(b.is_shut(d) && !b.doors[d].opens && b.truth().doors_opened == 0, "seed {seed}");
            b.raid.as_mut().unwrap().bag.takes(wares::EAST_KEY, true, 0.0);
            to(&mut b);
            b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(20)]).unwrap();
            assert!(b.is_shut(d), "another key");
            b.raid.as_mut().unwrap().bag.takes(wares::STRONG_KEY, true, 0.0);
            b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(20)]).unwrap();
            assert!(!b.is_shut(d) && state(&b).locks.len() == 1 && b.raid_truth().unwrap().unlocked == 1);
        }
    }

    #[test]
    fn a_gate_with_a_lock_lets_nobody_out_without_its_key() {
        for (gate, key) in [(1, wares::WEST_KEY), (2, wares::EAST_KEY)] {
            let mut b = raid(gate as u64);
            let area = state(&b).stage.plan.exits[gate].area;
            put(&mut b, area.middle(), 0.0);
            b.act_unseen(&[StepInput::wait(LEAVES + 30)]).unwrap();
            assert!(!b.over() && state(&b).leaving == 0);
            // The other key is none.
            b.raid.as_mut().unwrap().bag.takes(if gate == 1 { wares::EAST_KEY } else { wares::WEST_KEY }, true, 0.0);
            b.act_unseen(&[StepInput::wait(LEAVES)]).unwrap();
            assert!(!b.over());
            b.raid.as_mut().unwrap().bag.takes(key, true, 0.0);
            b.act_unseen(&[StepInput::wait(LEAVES)]).unwrap();
            let t = b.raid_truth().unwrap();
            assert!(b.over() && t.end == Some(End::Out) && t.gate == Some(gate));
        }
    }

    #[test]
    fn guns_parts_and_armour_he_does_not_need_go_into_the_bag_and_come_out_as_what_they_are() {
        let mut b = raid(6);
        b.raid.as_mut().unwrap().lying.clear();
        let press = |b: &mut Battle, key: &str| { b.act_unseen(&[StepInput::hold(&[key], 1), StepInput::wait(1)]).unwrap(); };
        // Two guns on him: a third, worse one, is goods. Its weight counts, on the back as in the bag.
        let gun = |gun: u8| Find::Gun(Piece { gun, mag: 0, parts: Parts::default() });
        let (free, light) = (state(&b).bag.free(), b.worn_kg());
        b.player_mut().kit.other = Some(Piece { gun: 0, mag: 30, parts: Parts::default().with(RAIL, LAMP) });
        assert!((b.worn_kg() - light - 3.9).abs() < 0.01, "{}", b.worn_kg() - light);
        let at = { let me = b.player(); [me.x, me.y, me.z] };
        b.fighters[0].spare = 200;
        b.lying.push(Lying { what: gun(2), at, taken: false });
        press(&mut b, "f");
        assert_eq!((state(&b).bag.count(wares::GUN + 2), state(&b).bag.free()), (1, free - 6));
        // A vest worse than his own, half shot.
        b.lays_kit(LootKind::Vest, Kit { left: 100.0, ..Kit::new(LootKind::Vest, 1) }, at);
        press(&mut b, "f");
        let n = state(&b).bag.all.iter().position(|p| p.ware == wares::VEST).expect("in the bag");
        assert_eq!((state(&b).bag.all[n].left, b.player().worn.vest, state(&b).bag.worth()), (50, 2, 240 + 45));
        b.leaves_behind(n);
        let lies = b.loot.last().unwrap();
        assert!(!lies.taken && lies.kind == LootKind::Vest && (b.kit_of(lies).unwrap().left - 100.0).abs() < 1.5);
        let n = state(&b).bag.all.iter().position(|p| p.ware == wares::GUN + 2).unwrap();
        b.leaves_behind(n);
        assert!(b.lying.last().is_some_and(|l| l.what == gun(2) && !l.taken));
        // Grenades lie in it too, and each that flies is gone from there.
        lay(&mut b, wares::GRENADE);
        press(&mut b, "f");
        assert_eq!((b.player().grenades, state(&b).bag.count(wares::GRENADE)), (1, 1));
        b.act_unseen(&[StepInput::hold(&["5"], 1), StepInput::wait(1), StepInput { buttons: vec!["0".into()], repeat: Repeat(3), ..StepInput::default() }, StepInput::wait(20)]).unwrap();
        assert_eq!((b.player().grenades, state(&b).bag.count(wares::GRENADE), b.flying.len()), (0, 0, 1));
        for (slot, kinds) in KINDS.iter().enumerate() {
            for kind in 1..=*kinds {
                assert_eq!(of(ware_of(&Find::Part { slot: slot as u8, kind }).unwrap()).sort, Sort::Part { slot: slot as u8, kind });
            }
        }
    }

    #[test]
    fn nobody_begins_where_he_sees_the_player() {
        for seed in 0..30 {
            let b = Battle::new(seed, BattleConfig::raid(0.0));
            let me = b.player();
            let gate = state(&b).stage.plan.gate().middle();
            assert!((me.x - gate[0]).hypot(me.z - gate[2]) > 30.0, "seed {seed}: beside the gate");
            for f in b.fighters[1..].iter().filter(|f| f.alive) {
                assert!((f.x - me.x).hypot(f.z - me.z) > BEGINS_M && b.blocked([me.x, me.y + 1.6, me.z], [f.x, f.y + 1.2, f.z]), "seed {seed}");
            }
        }
    }

    #[test]
    fn doors_kicks_leaning_free_look_and_armour_are_those_of_every_match() {
        let mut b = raid(9);
        b.raid.as_mut().unwrap().lying.clear();
        b.raid.as_mut().unwrap().chests.clear();
        let before = |b: &mut Battle, d: usize| { let door = *b.door(d); put(b, [door.at[0] + door.out.sin() * 1.1, door.at[1], door.at[2] + door.out.cos() * 1.1], door.out + std::f32::consts::PI); };
        let d = (0..b.doors.len()).find(|d| (b.door(*d).at[1] - foundry::GROUND).abs() < 0.01).unwrap();
        before(&mut b, d);
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(20)]).unwrap();
        assert!(!b.is_shut(d) && b.truth().doors_opened == 1);
        b.sets_door(d, 0.0);
        before(&mut b, d);
        // Some withstand the first.
        while b.is_shut(d) && b.step < 400 {
            b.act_unseen(&[StepInput::hold(&["f", "LeftShift"], 1), StepInput::wait(40)]).unwrap();
        }
        assert!(b.truth().doors_kicked >= 1 && !b.is_shut(d));
        b.act_unseen(&[StepInput::hold(&["q"], 30)]).unwrap();
        assert!(b.player().lean < -0.5);
        let yaw = b.player().yaw;
        b.act_unseen(&[StepInput { dx: 300, repeat: Repeat(2), ..StepInput::hold(&["LeftAlt"], 1) }]).unwrap();
        assert!(b.looks_aside > 0.3 && b.player().yaw == yaw);
        assert!(b.player().vest && b.player().worn.vest == 2);
    }
}
