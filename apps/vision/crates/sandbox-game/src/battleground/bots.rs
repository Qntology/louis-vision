//! Bots of three levels. All have the same rifle, health and senses; what differs is how soon they react, how steady they
//! aim, how long they remember, and above all what they do: the low one stands and shoots; the middle one goes behind
//! something to load and heal and keeps to what it last saw; the high one counts the rounds of the other, comes when he
//! has to load, throws grenades at who hides, and does not show itself twice at the same edge.
//!
//! A bot knows only what it saw inside its view with nothing between, and what it heard, with an error in the direction.

use serde::{Deserialize, Serialize};

use super::hearing::NoiseKind;
use super::senses::kind_of;
use super::world::{turn_between, Battle, LootKind, Solid, TALL};

/// What the better ones do in rooms.
#[path = "bots_rooms.rs"]
pub(super) mod in_rooms;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// As the bots were before there were levels: kept unchanged, to measure against.
    #[default]
    Old,
    Low,
    Middle,
    High,
    /// Half low, a third middle, the rest high.
    Mixed,
    /// As the bots of the official benchmark are said to be: most go about and only shoot when shot at, the others see somebody late and near.
    Calm,
}

impl Level {
    pub fn from_id(id: &str) -> Option<Level> {
        Some(match id {
            "old" => Level::Old,
            "low" => Level::Low,
            "middle" => Level::Middle,
            "high" => Level::High,
            "mixed" => Level::Mixed,
            "calm" => Level::Calm,
            _ => return None,
        })
    }

    pub(super) fn of_bot(self, chance: f32) -> Level {
        match self {
            Level::Mixed if chance < 0.5 => Level::Low,
            Level::Mixed if chance < 0.85 => Level::Middle,
            Level::Mixed => Level::High,
            level => level,
        }
    }
}

/// What a bot does with what it knows, in numbers that duels can choose. Health, harm, reaction and aim are not among them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Habits {
    /// Below this health it breaks the line first.
    pub hides_below: f32,
    /// How far it goes for cover.
    pub cover_m: f32,
    /// Rounds after which it takes the other's rifle for empty.
    pub counts_to: f32,
    /// From how near it comes when the other loads.
    pub comes_within: f32,
    /// Steps it keeps its rifle on the place where the other went.
    pub waits: f32,
    /// Side steps in a fight, metres a second.
    pub sways: f32,
    /// Loads in a pause when fewer rounds are left.
    pub loads_below: f32,
}

impl Default for Habits {
    fn default() -> Self {
        Habits { hides_below: 40.0, cover_m: 22.0, counts_to: 26.0, comes_within: 30.0, waits: 100.0, sways: 2.4, loads_below: 12.0 }
    }
}

/// What the high bots chose for themselves in duels against the written high and middle ones (examples/battle_habits.rs, 2026-12-27). In 600 duels
/// nobody had seen they won 56.4 % against the written habits, 83.9 % against the middle ones (written: 78.3 %).
pub const LEARNED: Habits = Habits { hides_below: 19.2, cover_m: 17.2, counts_to: 23.6, comes_within: 33.9, waits: 127.0, sways: 1.9, loads_below: 11.1 };

impl Habits {
    pub const COUNT: usize = 7;
    /// The least and the most of every number, in the order of the fields.
    pub const SPAN: [(f32, f32); Self::COUNT] = [(0.0, 80.0), (3.0, 30.0), (12.0, 31.0), (0.0, 60.0), (10.0, 260.0), (0.0, 4.3), (2.0, 24.0)];

    pub fn to_array(self) -> [f32; Self::COUNT] {
        [self.hides_below, self.cover_m, self.counts_to, self.comes_within, self.waits, self.sways, self.loads_below]
    }

    pub fn from_array(v: [f32; Self::COUNT]) -> Self {
        let v: [f32; Self::COUNT] = std::array::from_fn(|i| v[i].clamp(Self::SPAN[i].0, Self::SPAN[i].1));
        Habits { hides_below: v[0], cover_m: v[1], counts_to: v[2], comes_within: v[3], waits: v[4], sways: v[5], loads_below: v[6] }
    }
}

struct Skill {
    /// Farther than this it notices nobody.
    reach: f32,
    /// Steps from the first sight to the first shot, at least and at most.
    react: (u32, u32),
    /// Radians a step.
    turn: f32,
    /// Error of the aim at first sight and after it has settled, and the part that is left after a step.
    aim: (f32, f32, f32),
    /// Steps by which its aim comes after one who moves, and how well it leads him.
    late: (u64, f32),
    burst: (u32, u32),
    pause: (u32, u32),
    /// Steps an enemy out of sight is remembered.
    memory: u64,
    /// How far it minds shots and steps, and the error of the direction it hears.
    hears: (f32, f32, f32),
    /// How far it goes for cover; 0: it does not.
    cover: f32,
    /// Counts rounds, comes when the other loads, throws grenades.
    clever: bool,
}

/// Of the calm ones so many shoot only at who has shot at them.
pub(super) const PEACEFUL: f32 = 0.65;
/// In a zone smaller than this the peaceful ones fight as well. Else a third of all would stand together at the end.
const CROWDED_M: f32 = 25.0;
const CALM: Skill = Skill { reach: 38.0, react: (36, 60), turn: 0.07, aim: (0.11, 0.05, 0.98), late: (10, 0.2), burst: (4, 9), pause: (12, 26), memory: 45, hears: (25.0, 0.0, 0.6), cover: 0.0, clever: false };
const LOW: Skill = Skill { reach: 95.0, react: (27, 39), turn: 0.09, aim: (0.09, 0.034, 0.97), late: (8, 0.3), burst: (6, 12), pause: (6, 15), memory: 30, hears: (60.0, 0.0, 0.6), cover: 0.0, clever: false };
const MIDDLE: Skill = Skill { reach: 95.0, react: (15, 24), turn: 0.13, aim: (0.06, 0.019, 0.95), late: (6, 0.7), burst: (3, 6), pause: (5, 12), memory: 150, hears: (140.0, 30.0, 0.35), cover: 9.0, clever: false };
const HIGH: Skill = Skill { reach: 95.0, react: (9, 14), turn: 0.2, aim: (0.04, 0.010, 0.92), late: (4, 0.9), burst: (3, 5), pause: (4, 9), memory: 300, hears: (180.0, 45.0, 0.15), cover: 22.0, clever: true };

impl Level {
    pub fn habits(self) -> Habits {
        if self == Level::High { LEARNED } else { Habits::default() }
    }

    /// Goes through windows, behind things, and through doors with its boot.
    pub(super) fn knows_how(self) -> bool {
        matches!(self, Level::Middle | Level::High)
    }

    fn skill(self) -> &'static Skill {
        match self {
            Level::Middle => &MIDDLE,
            Level::High => &HIGH,
            Level::Calm => &CALM,
            _ => &LOW,
        }
    }
}

/// Somebody a bot knows of.
#[derive(Clone, Copy, Debug)]
pub(super) struct Known {
    pub(super) who: usize,
    /// Where it saw or believes him.
    pub(super) at: (f32, f32),
    pub(super) step: u64,
    pub(super) seen: bool,
}

/// The lens of a lamp that is on: where it is seen, and when it was last.
#[derive(Clone, Copy, Debug)]
struct Light {
    who: usize,
    at: [f32; 3],
    step: u64,
}

/// So many steps after it went out it still fires at where the light was.
const AFTER_IT: u64 = 10;
/// How much wider of it the aim goes for one who is blind of it: no sights are to be seen before a glare, nor how he stands behind it.
const GLARE_OFF: f32 = 11.0;
/// He who holds it stands under it.
const UNDER_IT: f32 = 0.35;
/// Out of the dark nobody knows at once what a light is.
const LIGHT_SLOWER: f32 = 1.4;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mind {
    pub level: Level,
    pub habits: Habits,
    pub peaceful: bool,
    /// When it was last hit.
    pub hit_at: Option<u64>,
    pub(super) known: Option<Known>,
    react_left: u32,
    aim_size: f32,
    aim_off: (f32, f32),
    burst_left: u32,
    pause_left: u32,
    cover: Option<(f32, f32)>,
    /// Rounds of the known one since he last loaded, and when the last was heard.
    rounds: u32,
    round_at: u64,
    side: f32,
    pushed: u64,
    /// A lamp that looks its way, seen while nobody was.
    light: Option<Light>,
    /// Whose drone it is at, and when it saw that last.
    drone: Option<(usize, u64)>,
    /// Which way it leans out just now, and until when it stays behind its cover.
    leans: f32,
    stays_in: u64,
    /// What it is at in a room or before its door.
    at_door: in_rooms::AtDoor,
    /// It waits for somebody with the rifle at its shoulder; that tires its arms as it does everybody's.
    pub(super) waits_up: bool,
}

impl Mind {
    /// The side it tries first.
    pub(super) fn side(&self) -> f32 {
        if self.side < 0.0 { -1.0 } else { 1.0 }
    }

    #[cfg(test)]
    pub(super) fn tries(&mut self, side: f32) {
        self.side = side;
    }
}

impl super::world::Fighter {
    /// What a bot is at, for a log.
    pub fn bot_says(&self) -> String {
        format!("knows {:?} {:?} react {}", self.mind.known, self.mind.at_door, self.mind.react_left)
    }
}

impl Battle {
    /// Whether he knows of a thing in the air: he has it before his eyes, or it has hit a wall or the floor and a third of a second has gone by. Nobody turns from
    /// what is still behind a wall. By the rules of old he knew of all of them.
    fn notices_what_flies(&self, i: usize, g: &super::world::Flying) -> bool {
        const TAKES: u32 = 10;
        if !self.config.inertia {
            return true;
        }
        let f = &self.fighters[i];
        let in_view = turn_between(f.yaw, (g.at[0] - f.x).atan2(g.at[2] - f.z)).abs() < 0.9 && !self.blocked(f.eye(), g.at);
        let heard = g.touched && (g.kind != LootKind::Stun || g.left + TAKES <= super::world::STUN_AFTER_TOUCH);
        // What he sees come he has to take for what it is as well.
        heard || in_view && g.flown > TAKES
    }

    pub(super) fn think_with_skill(&mut self, i: usize) {
        self.fighters[i].mind.leans = 0.0;
        self.fighters[i].mind.waits_up = false;
        self.does_what_it_can(i);
        self.leans(i, self.fighters[i].mind.leans);
    }

    fn does_what_it_can(&mut self, i: usize) {
        let skill = self.fighters[i].mind.level.skill();
        if (self.step + i as u64) % 6 == 0 {
            self.perceive(i, skill);
        }
        if self.fighters[i].heal_left == 0 && self.fighters[i].throw_left == 0 && self.minds_a_drone(i, skill) {
            return;
        }
        let f = &self.fighters[i];
        let (mind, here) = (f.mind, (f.x, f.z));
        if f.heal_left > 0 && mind.known.is_none_or(|k| !k.seen) {
            self.fighters[i].moving = false;
            return;
        }
        // It stands to throw: in a run the throw would fly past.
        if f.throw_left > 0 && self.config.real {
            self.fighters[i].moving = false;
            return;
        }
        // Away from a grenade that lies near and can be seen or was heard.
        if skill.cover > 0.0 {
            if let Some(g) = self.flying.iter().find(|g| (g.at[0] - here.0).hypot(g.at[2] - here.1) < 10.0 && self.notices_what_flies(i, g)).map(|g| (g.at[0], g.at[2])) {
                let away = (here.0 - g.0).atan2(here.1 - g.1);
                self.go(i, away, 6.2);
                return;
            }
        }
        let late = self.is_late(i);
        let Some(known) = mind.known.filter(|_| f.armed && (!mind.peaceful || self.next_zone.r < CROWDED_M || mind.hit_at.is_some_and(|at| self.step < at + 240))) else {
            if f.health < 60.0 && f.medkits > 0 && !late && self.zone.outside(here.0, here.1) == 0.0 {
                self.start_to_heal(i);
                return;
            }
            self.wander(i);
            return;
        };
        let far = (known.at.0 - here.0).hypot(known.at.1 - here.1);
        if late && !(known.seen && far < 25.0) {
            self.wander(i);
            return;
        }
        if known.seen {
            self.fight(i, known, far, skill);
        } else if !self.fires_at_a_light(i, skill) && !self.waits_in_a_room(i, known, far, skill) {
            self.wait_or_come(i, known, far, skill);
        }
    }

    /// The next zone is not reached yet and the time for it runs out.
    pub(super) fn is_late(&self, i: usize) -> bool {
        let f = &self.fighters[i];
        let to_go = self.next_zone.outside(f.x, f.z);
        let (shrinks, left) = self.zone_clock_s();
        to_go > 0.0 && (shrinks || to_go / 4.0 + 12.0 > left)
    }

    /// Looks and listens on its usual beat, whatever else it is at. True: it sees somebody.
    pub(super) fn looks_about(&mut self, i: usize) -> bool {
        if (self.step + i as u64) % 6 == 0 {
            self.perceive(i, self.fighters[i].mind.level.skill());
        }
        self.fighters[i].mind.known.is_some_and(|k| k.seen)
    }

    fn perceive(&mut self, i: usize, skill: &Skill) {
        let near = |j: usize| (self.fighters[j].x - self.fighters[i].x).hypot(self.fighters[j].z - self.fighters[i].z);
        let seen = (0..self.fighters.len()).filter(|&j| j != i && self.is_foe(i, j) && self.fighters[j].alive && near(j) < skill.reach && self.sees(i, j, skill.reach)).min_by(|a, b| near(*a).total_cmp(&near(*b)));
        let (mut mind, here, now) = (self.fighters[i].mind, (self.fighters[i].x, self.fighters[i].z), self.step);
        // What sounds near, one after the other: rounds of the known one are counted, somebody unknown is turned to.
        let heard: Vec<_> = self.noises.iter().filter(|n| n.by != i && self.is_foe(i, n.by) && now - n.step < 6).copied().collect();
        for n in heard {
            let far = (n.at[0] - here.0).hypot(n.at[2] - here.1);
            // A door that is kicked in says as much as feet, and much farther.
            let kicked = n.kind == super::SoundKind::Kick;
            let searched = matches!(n.kind, super::SoundKind::Search | super::SoundKind::Call | super::SoundKind::Answer);
            let Some(kind) = kind_of(n.kind).or((kicked || searched).then_some(NoiseKind::Steps)) else { continue };
            let reach = n.carries * match kind {
                NoiseKind::Shot => skill.hears.0,
                NoiseKind::Steps if kicked => skill.hears.0.min(super::kicks::HEARD_M),
                NoiseKind::Steps => skill.hears.1.min(if n.kind == super::SoundKind::Run { 56.0 } else { 23.0 }),
                NoiseKind::Reload | NoiseKind::Pin => skill.hears.1.min(22.0),
            };
            if far > self.hears_from(i, n.kind, reach) {
                continue;
            }
            if mind.known.is_some_and(|k| k.who == n.by) {
                match kind {
                    NoiseKind::Shot => {
                        mind.rounds = if n.step.saturating_sub(mind.round_at) > 62 { 1 } else { mind.rounds + 1 };
                        mind.round_at = n.step;
                    }
                    // The magazine is out of his rifle now.
                    NoiseKind::Reload => (mind.rounds, mind.round_at) = (30, n.step),
                    _ => {}
                }
            }
            if seen.is_none() && mind.known.is_none_or(|k| !k.seen && now - k.step > 20) {
                let (err, how_far) = (self.rng.range_f32(-1.0, 1.0) * skill.hears.2 * self.ears_err(i), far * self.rng.range_f32(0.75, 1.3));
                let way = (n.at[0] - here.0).atan2(n.at[2] - here.1) + err;
                let who_else = mind.known.is_none_or(|k| k.who != n.by);
                mind.known = Some(Known { who: n.by, at: (here.0 + way.sin() * how_far, here.1 + way.cos() * how_far), step: now, seen: false });
                if who_else {
                    (mind.rounds, mind.round_at) = (u32::from(kind == NoiseKind::Shot), n.step);
                }
            }
        }
        if let Some((who, at)) = (seen.is_none() && mind.known.is_none_or(|k| !k.seen && now > k.step + 20)).then(|| self.sees_a_lamp(i)).flatten() {
            mind.known = Some(Known { who, at, step: now, seen: false });
        }
        if self.config.lamps_draw_fire {
            mind.light = mind.light.filter(|l| seen.is_none() && now <= l.step + AFTER_IT);
            if let Some((who, at)) = seen.is_none().then(|| self.lens_seen_by(i)).flatten() {
                if mind.light.is_none_or(|l| l.who != who) {
                    let (low, high) = skill.react;
                    mind.react_left = ((low + self.rng.below(high - low + 1)) as f32 * LIGHT_SLOWER).round() as u32;
                    mind.aim_size = skill.aim.0;
                }
                mind.light = Some(Light { who, at, step: now });
                mind.known = Some(Known { who, at: (at[0], at[2]), step: now, seen: false });
            }
        }
        match seen {
            Some(j) => {
                let again = mind.known.is_some_and(|k| k.who == j);
                if !mind.known.is_some_and(|k| k.seen && k.who == j) {
                    let (low, high) = skill.react;
                    mind.react_left = (low + self.rng.below(high - low + 1)) / if again { 2 } else { 1 };
                    mind.react_left = (mind.react_left as f32 * self.slower_in_the_dark(i, j)).round() as u32;
                    mind.aim_size = if again { (skill.aim.0 + skill.aim.1) / 2.0 } else { skill.aim.0 };
                    mind.side = if self.rng.below(2) == 0 { 1.0 } else { -1.0 };
                }
                mind.known = Some(Known { who: j, at: (self.fighters[j].x, self.fighters[j].z), step: now, seen: true });
            }
            None => {
                mind.known = mind.known.map(|k| Known { seen: false, ..k }).filter(|k| now - k.step < skill.memory);
                if mind.known.is_none() {
                    (mind.cover, mind.rounds, mind.light) = (None, 0, None);
                }
            }
        }
        self.fighters[i].mind = mind;
    }

    fn turn_to(&mut self, i: usize, way: f32, skill: &Skill) -> f32 {
        let f = &mut self.fighters[i];
        f.yaw += turn_between(f.yaw, way).clamp(-skill.turn, skill.turn);
        turn_between(f.yaw, way).abs()
    }

    fn fight(&mut self, i: usize, known: Known, far: f32, skill: &Skill) {
        let (mut mind, mag, health) = (self.fighters[i].mind, self.fighters[i].mag, self.fighters[i].health);
        // Empty or badly hurt it breaks the line first, if it knows how.
        if skill.cover > 0.0 && (mag == 0 || self.fighters[i].reload_left > 0 || health < mind.habits.hides_below) {
            if self.take_cover(i, known.at, skill) {
                return;
            }
            // Nothing to stand behind: smoke at its own feet, and then to the side.
            if self.fighters[i].smokes > 0 && far > 10.0 {
                self.fighters[i].pitch = -1.0;
                self.fighters[i].throw_hard = 0.35;
                self.pull_pin(i, LootKind::Smoke);
                return;
            }
        }
        if mag == 0 {
            self.reload(i);
        }
        // Of one who leans out from behind something the chest may be hidden: then it is the head.
        let him = &self.fighters[known.who];
        let part = if him.lean != 0.0 && self.blocked(self.fighters[i].eye(), him.chest()) { him.eye() } else { him.chest() };
        let (ty, beside) = (part[1], if him.lean != 0.0 { (part[0] - him.x, part[2] - him.z) } else { (0.0, 0.0) });
        let from_cover = self.leans_out_to(i, part);
        let (mut tx, mut tz) = self.fighters[known.who].taken_to_be(self.step, skill.late.0, skill.late.1);
        let mut ty = ty;
        if self.config.real {
            // Before him by as much as he goes while the bullet flies, and higher the farther; as well as it can.
            let own = self.flies(i);
            let flies = super::fly::flight_s(own, far) * 30.0;
            let (nx, nz) = self.fighters[known.who].taken_to_be(self.step, 1, 0.0);
            let (bx, bz) = self.fighters[known.who].taken_to_be(self.step, 4, 0.0);
            (tx, tz) = (tx + (nx - bx) / 3.0 * flies * skill.late.1, tz + (nz - bz) / 3.0 * flies * skill.late.1);
            ty += super::fly::hold_over(own, far) * skill.late.1;
        }
        (tx, tz) = (tx + beside.0, tz + beside.1);
        let [x, eye, z] = self.fighters[i].eye();
        // The error of the aim wanders and settles while it stays on the same one.
        mind.aim_size = skill.aim.1 + (mind.aim_size - skill.aim.1) * skill.aim.2;
        if self.step % 9 == 0 {
            let size = mind.aim_size * if self.config.handling { super::arms::BOTS_AIM } else { 1.0 };
            mind.aim_off = (self.rng.range_f32(-1.0, 1.0) * size, self.rng.range_f32(-0.6, 0.6) * size);
        }
        let way = (tx - x).atan2(tz - z) + mind.aim_off.0;
        let off = self.turn_to(i, way, skill);
        self.fighters[i].pitch = ((ty - eye) / far.max(0.5)).atan() + mind.aim_off.1;
        self.fighters[i].moving = false;
        mind.react_left = mind.react_left.saturating_sub(1);
        if mind.react_left == 0 && off < 0.05 && mag > 0 && self.fighters[i].reload_left == 0 {
            self.fires_in_bursts(i, &mut mind, far, from_cover.is_some(), skill);
        }
        // Those who know how do not stand still in front of a rifle.
        if let Some(side) = from_cover {
            mind.leans = if self.step < mind.stays_in { 0.0 } else { side };
        } else if skill.cover > 0.0 && far < 60.0 {
            if self.rng.below(24) == 0 {
                mind.side = -mind.side;
            }
            let yaw = self.fighters[i].yaw;
            self.walk(i, yaw + mind.side * 1.57, mind.habits.sways);
        }
        self.fighters[i].mind = mind;
    }

    /// Somebody's drone is over it: those who know how shoot at it while nobody else is to be seen, and whoever sees it leave a hand or come back to one knows
    /// where he stands. Of one it only hears it looks up for.
    fn minds_a_drone(&mut self, i: usize, skill: &Skill) -> bool {
        let f = &self.fighters[i];
        if self.drones.is_empty() || !f.armed || skill.cover == 0.0 || f.mind.known.is_some_and(|k| k.seen || self.step < k.step + 60) {
            return false;
        }
        let Some((k, far, sees)) = self.drone_over(i, 1.0) else { return false };
        let (d, mut mind) = (self.drones[k], f.mind);
        if sees {
            if let Some(known) = self.drone_shows_its_owner(k) {
                self.fighters[i].mind.known = Some(known);
                self.tally.given_away += u32::from(known.who == self.me);
                return false;
            }
        }
        let ([x, eye, z], can) = (f.eye(), f.mag > 5 && f.reload_left == 0 && f.heal_left == 0);
        if !sees || !can {
            // It listens for where it hums, for a moment, and goes its way again.
            if far > 35.0 || self.step % 300 > 45 {
                return false;
            }
            self.turn_to(i, (d.at[0] - x).atan2(d.at[2] - z), skill);
            self.fighters[i].moving = false;
            return true;
        }
        if !mind.drone.is_some_and(|(by, at)| by == d.by && self.step < at + 60) {
            let (low, high) = skill.react;
            (mind.react_left, mind.aim_size) = (2 * (low + self.rng.below(high - low + 1)), skill.aim.0);
        }
        mind.drone = Some((d.by, self.step));
        mind.aim_size = skill.aim.1 + (mind.aim_size - skill.aim.1) * skill.aim.2;
        if self.step % 9 == 0 {
            let size = mind.aim_size * if self.config.handling { super::arms::BOTS_AIM } else { 1.0 };
            mind.aim_off = (self.rng.range_f32(-1.0, 1.0) * size, self.rng.range_f32(-0.6, 0.6) * size);
        }
        // Before it by as much as it flies while the round does, as well as it can.
        let flies = if self.config.real { super::fly::flight_s(self.flies(i), far) * skill.late.1 } else { 0.0 };
        let to = [0, 1, 2].map(|n| d.at[n] + d.speed[n] * flies);
        let flat = (to[0] - x).hypot(to[2] - z).max(0.3);
        let off = self.turn_to(i, (to[0] - x).atan2(to[2] - z) + mind.aim_off.0, skill);
        self.fighters[i].pitch = ((to[1] - eye) / flat).atan() + mind.aim_off.1;
        self.fighters[i].moving = false;
        mind.react_left = mind.react_left.saturating_sub(1);
        if mind.react_left == 0 && off < 0.06 {
            self.fires_in_bursts(i, &mut mind, far, false, skill);
        }
        self.fighters[i].mind = mind;
        true
    }

    /// Somebody's lamp shines and he himself is not to be seen: it fires at the light. The nearer it is and the straighter into its eyes, the wider it goes.
    fn fires_at_a_light(&mut self, i: usize, skill: &Skill) -> bool {
        let f = &self.fighters[i];
        let mut mind = f.mind;
        let Some(light) = mind.light.filter(|l| self.step <= l.step + AFTER_IT) else { return false };
        if f.mag == 0 || f.reload_left > 0 || f.heal_left > 0 || skill.cover > 0.0 && f.health < mind.habits.hides_below {
            return false;
        }
        let ([x, eye, z], blind) = (f.eye(), f.kit.dazzled);
        let far = (light.at[0] - x).hypot(light.at[2] - z);
        mind.aim_size = skill.aim.1 + (mind.aim_size - skill.aim.1) * skill.aim.2;
        if self.step % 9 == 0 {
            let size = mind.aim_size * if self.config.handling { super::arms::BOTS_AIM } else { 1.0 } * (1.0 + GLARE_OFF * blind);
            mind.aim_off = (self.rng.range_f32(-1.0, 1.0) * size, self.rng.range_f32(-0.6, 0.6) * size);
        }
        let off = self.turn_to(i, (light.at[0] - x).atan2(light.at[2] - z) + mind.aim_off.0, skill);
        // How far off a light is nobody sees; it holds over it as one does for a fight in the dark.
        let over = if self.config.real { super::fly::hold_over(self.flies(i), far.min(40.0)) * skill.late.1 } else { 0.0 };
        self.fighters[i].pitch = ((light.at[1] - UNDER_IT + over - eye) / far.max(0.5)).atan() + mind.aim_off.1;
        self.fighters[i].moving = false;
        mind.react_left = mind.react_left.saturating_sub(1);
        if mind.react_left == 0 && off < 0.05 {
            self.fires_in_bursts(i, &mut mind, far, false, skill);
        }
        if skill.cover > 0.0 && far < 60.0 {
            let yaw = self.fighters[i].yaw;
            self.walk(i, yaw + mind.side() * 1.57, mind.habits.sways);
        }
        self.fighters[i].mind = mind;
        true
    }

    /// One step of a fight in which its rifle points where it wants it.
    fn fires_in_bursts(&mut self, i: usize, mind: &mut Mind, far: f32, from_cover: bool, skill: &Skill) {
        if mind.burst_left > 0 {
            let before = self.fighters[i].mag;
            let spread = if self.config.handling { self.strays_of(i, far) } else { 0.004 };
            self.fire(i, spread);
            mind.burst_left -= before - self.fighters[i].mag;
            if mind.burst_left == 0 {
                // The farther he is, the longer it lets the rifle settle.
                mind.pause_left = skill.pause.0 + self.rng.below(skill.pause.1 - skill.pause.0 + 1) + if far > 45.0 { 5 } else { 0 };
                if from_cover && skill.clever {
                    // Back behind it, and out again a little later.
                    mind.stays_in = self.step + 12 + self.rng.below(18) as u64;
                }
            }
        } else if mind.pause_left > 0 {
            mind.pause_left -= 1;
        } else {
            mind.burst_left = if far < 15.0 { 12 } else { skill.burst.0 + self.rng.below(skill.burst.1 - skill.burst.0 + 1) };
        }
    }

    fn wait_or_come(&mut self, i: usize, known: Known, far: f32, skill: &Skill) {
        let (now, f) = (self.step, &self.fighters[i]);
        let (mag, health, medkits, grenades, mut mind) = (f.mag, f.health, f.medkits, f.grenades, f.mind);
        let way = (known.at.0 - f.x).atan2(known.at.1 - f.z);
        if skill.cover > 0.0 {
            let needs = (mag as f32) < mind.habits.loads_below && f.spare > 0 || health < 60.0 && medkits > 0;
            if needs && self.take_cover(i, known.at, skill) {
                return;
            }
            if needs {
                self.turn_to(i, way, skill);
                self.settle(i);
                return;
            }
        } else if mag < 10 {
            self.reload(i);
        }
        if skill.clever {
            let empty = mind.rounds as f32 >= mind.habits.counts_to && now - mind.round_at < 55;
            if empty && far < mind.habits.comes_within && health > 45.0 && now > mind.pushed + 150 || (now < mind.pushed + 45 && mind.pushed > 0) {
                if now > mind.pushed + 150 {
                    mind.pushed = now;
                    self.fighters[i].mind = mind;
                }
                if !self.goes_in_by_the_rules(i, known, skill) {
                    self.go(i, way, 6.2);
                }
                return;
            }
            // At walls nothing is thrown: to somebody in a house it has to have a way in, by a door or a window.
            let walls = self.config.inertia && self.room_of([known.at.0, self.fighters[i].y + 0.6, known.at.1]).is_some() && self.room_of([self.fighters[i].x, self.fighters[i].y + 0.1, self.fighters[i].z]).is_none();
            if walls && now - known.step > 20 && now - known.step < 150 && self.throws_in_first(i, &[known.at]) {
                mind.pushed = now + 40;
                self.fighters[i].mind = mind;
                return;
            }
            // Blinds him first, then goes in.
            if !walls && self.fighters[i].stuns > 0 && (7.0..17.0).contains(&far) && now - known.step > 20 && now - known.step < 150 && self.turn_to(i, way, skill) < 0.05 {
                self.fighters[i].throw_hard = (far / self.throws_to()).sqrt().clamp(0.4, 1.0);
                self.fighters[i].pitch = 0.3;
                self.pull_pin(i, LootKind::Stun);
                mind.pushed = now + 40;
                self.fighters[i].mind = mind;
                return;
            }
            // Somebody behind something at the length of a throw, and still there.
            if !walls && grenades > 0 && (12.0..32.0).contains(&far) && now - known.step > 30 && now - known.step < 150 && self.turn_to(i, way, skill) < 0.05 {
                self.fighters[i].throw_hard = (far / self.throws_to()).sqrt().clamp(0.4, 1.0);
                self.fighters[i].pitch = 0.3;
                self.pull_pin(i, LootKind::Grenade);
                return;
            }
        }
        // It keeps its rifle on the place where he went; then it goes and looks, or goes its own way.
        let waits = if skill.cover > 0.0 { mind.habits.waits as u64 } else { 20 };
        if now - known.step < waits || far > 70.0 {
            self.turn_to(i, way, skill);
            self.fighters[i].pitch = 0.0;
            self.fighters[i].moving = false;
            // Behind something it leans out for a look, and back.
            if now >= mind.stays_in && now % 60 < 38 {
                let at = [known.at.0, self.stands_at(known.at, self.fighters[i].y) + 1.2, known.at.1];
                self.fighters[i].mind.leans = self.leans_out_to(i, at).unwrap_or(0.0);
            }
            if far > 70.0 && now - known.step > 45 {
                self.fighters[i].mind.known = None;
            }
        } else if skill.clever && health > 60.0 {
            if !self.goes_in_by_the_rules(i, known, skill) {
                self.go(i, way, 2.4);
            }
        } else {
            self.wander(i);
        }
    }

    /// Loads or heals where it is.
    fn settle(&mut self, i: usize) {
        let f = &self.fighters[i];
        if f.mag < 20 && f.spare > 0 {
            self.reload(i);
        } else if f.health < 60.0 && f.reload_left == 0 {
            self.start_to_heal(i);
        }
        self.fighters[i].moving = false;
    }

    /// Goes to the nearest place that hides it from `from`, and there does what it came for. False when there is none.
    fn take_cover(&mut self, i: usize, from: (f32, f32), skill: &Skill) -> bool {
        let here = (self.fighters[i].x, self.fighters[i].z);
        // Above, a floor and four walls are cover enough, for as long as there is something to do there.
        if !self.in_works() && self.upstairs(i).is_some() {
            let f = &self.fighters[i];
            let busy = f.reload_left > 0 || f.heal_left > 0 || f.mag < 20 && f.spare > 0 || f.health < 60.0 && f.medkits > 0;
            if busy {
                self.settle(i);
            }
            return busy;
        }
        let level = self.fighters[i].y;
        if self.hides(here, from, level) {
            self.fighters[i].mind.cover = Some(here);
            self.settle(i);
            return true;
        }
        let known = self.fighters[i].mind.cover.filter(|c| self.hides(*c, from, level));
        let Some(to) = known.or_else(|| self.nearest_cover_on(here, from, level, skill.cover.min(self.fighters[i].mind.habits.cover_m))) else { return false };
        self.fighters[i].mind.cover = Some(to);
        self.go(i, (to.0 - here.0).atan2(to.1 - here.1), 6.2);
        true
    }

    /// Whether somebody who stands at `at` cannot be seen from a standing eye at `from`.
    fn hides(&self, at: (f32, f32), from: (f32, f32), level: f32) -> bool {
        let (y, e) = (self.stands_at(at, level), self.stands_at(from, level));
        self.blocked([from.0, e + 1.6, from.1], [at.0, y + TALL[0] * 0.75, at.1])
    }

    /// How high somebody stands at a place who comes there from this level: in a works on the floor of that level, on the island on the land.
    pub(super) fn stands_at(&self, at: (f32, f32), level: f32) -> f32 {
        if self.in_works() { self.support(at.0, at.1, level + 0.1) } else { self.land.surface(at.0, at.1) }
    }

    /// Whether he could stand there, on that level.
    fn free_on(&self, at: (f32, f32), level: f32) -> bool {
        if self.in_works() { let y = self.stands_at(at, level); (y - level).abs() < 0.6 && self.room_for([at.0, y, at.1]) } else { self.free(at.0, at.1) }
    }

    pub(super) fn nearest_cover(&self, here: (f32, f32), from: (f32, f32), reach: f32) -> Option<(f32, f32)> {
        self.nearest_cover_on(here, from, 0.0, reach)
    }

    /// The same for somebody on a level of a works.
    pub(super) fn nearest_cover_on(&self, here: (f32, f32), from: (f32, f32), level: f32, reach: f32) -> Option<(f32, f32)> {
        let mut best: Option<(f32, (f32, f32))> = None;
        self.around(here.0, here.1, reach, |b| {
            if !matches!(b.solid, Solid::Wall | Solid::Rock | Solid::Trunk) || b.y[1] < self.stands_at((b.lo[0], b.lo[1]), level) + 1.3 || self.in_works() && b.y[0] > level + 0.5 {
                return;
            }
            // Behind its middle, as seen from the other.
            let middle = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0);
            let way = (middle.0 - from.0).atan2(middle.1 - from.1);
            let deep = ((b.hi[0] - b.lo[0]) * way.sin().abs() + (b.hi[1] - b.lo[1]) * way.cos().abs()) / 2.0 + 0.55;
            let spot = (middle.0 + way.sin() * deep, middle.1 + way.cos() * deep);
            let far = (spot.0 - here.0).hypot(spot.1 - here.1);
            if far < reach && best.is_none_or(|(d, _)| far < d) && self.free_on(spot, level) && self.hides(spot, from, level) && self.straight_on(here, spot, level) {
                best = Some((far, spot));
            }
        });
        best.map(|(_, spot)| spot)
    }

    /// Whether one can walk there without turning. Behind a wall there may be a room, and its door elsewhere.
    pub(super) fn straight(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        self.straight_on(from, to, 0.0)
    }

    fn straight_on(&self, from: (f32, f32), to: (f32, f32), level: f32) -> bool {
        let steps = ((from.0 - to.0).hypot(from.1 - to.1) / 0.4).ceil().max(1.0);
        (1..=steps as u32).all(|k| {
            let t = k as f32 / steps;
            self.free_on((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t), level)
        })
    }

    /// Hit from where it does not look: it knows about where from, as well as it can tell directions.
    pub(super) fn feels_hit(&mut self, i: usize, by: usize) {
        let mind = self.fighters[i].mind;
        if mind.level == Level::Old || mind.known.is_some_and(|k| k.seen) {
            return;
        }
        let (dx, dz) = (self.fighters[by].x - self.fighters[i].x, self.fighters[by].z - self.fighters[i].z);
        let way = dx.atan2(dz) + self.rng.range_f32(-1.0, 1.0) * mind.level.skill().hears.2;
        let far = dx.hypot(dz) * self.rng.range_f32(0.7, 1.4);
        let at = (self.fighters[i].x + way.sin() * far, self.fighters[i].z + way.cos() * far);
        let step = self.step;
        let mind = &mut self.fighters[i].mind;
        mind.rounds = if mind.known.is_some_and(|k| k.who == by) { mind.rounds } else { 1 };
        mind.known = Some(Known { who: by, at, step, seen: false });
    }

    /// Who knows how goes through a window rather than round the house.
    pub(super) fn over_it(&mut self, i: usize, way: f32) -> bool {
        matches!(self.fighters[i].mind.level, Level::Middle | Level::High) && turn_between(self.fighters[i].yaw, way).abs() < 0.3 && self.vault(i)
    }

    /// Whether it is above the ground floor, and of which house.
    pub(super) fn upstairs(&self, i: usize) -> Option<usize> {
        let f = &self.fighters[i];
        self.room_of([f.x, f.y + 0.1, f.z]).filter(|r| r.1 > 0).map(|r| r.0)
    }

    /// The next place on the way to one that may be on another storey: the foot or the head of the stairs, or the place itself.
    pub(super) fn next_on_the_way(&self, i: usize, to: [f32; 3]) -> (f32, f32) {
        let f = &self.fighters[i];
        let (here, there) = (self.room_of([f.x, f.y + 0.1, f.z]), self.room_of([to[0], to[1] + 0.1, to[2]]));
        let stairs = |house: usize, from: u32| self.houses[house].flight(from);
        // Whether it is on the line of the stairs, from the one end to the part `until` of the way to the other. Being near an end alone is
        // forgotten with the first step away from it.
        let begun = |a: [f32; 3], b: [f32; 3], until: f32| {
            let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
            let long = dx.hypot(dz);
            let (px, pz) = (f.x - a[0], f.z - a[2]);
            let (along, aside) = ((px * dx + pz * dz) / long, (px * dz - pz * dx).abs() / long);
            aside < 0.5 && along > -0.45 && along < long * until
        };
        let flat = |p: [f32; 3]| (p[0], p[2]);
        // On the stairs it goes on as it meant to: the storey from which this flight goes up.
        let climbs = |house: usize| { let up = f.y - self.houses[house].floor; let from = (up / super::rooms::STOREY).max(0.0).floor(); let over = up - from * super::rooms::STOREY; (over > 0.25 && over < super::rooms::STOREY - 0.05).then_some(from as u32) };
        // Above, round the hole over the stairs that come up to this storey.
        let round = |house: usize, storey: u32, to: (f32, f32)| {
            let hole = (1..20).any(|k| { let t = k as f32 / 20.0; self.support(f.x + (to.0 - f.x) * t, f.z + (to.1 - f.z) * t, f.y) < f.y - 0.6 });
            match storey.checked_sub(1).and_then(|s| stairs(house, s)).filter(|_| hole) {
                Some((foot, head)) => {
                    let home = &self.houses[house];
                    let middle = ((foot[0] + head[0]) / 2.0, (foot[2] + head[2]) / 2.0);
                    let (cx, cz) = ((home.lo[0] + home.hi[0]) / 2.0 - middle.0, (home.lo[1] + home.hi[1]) / 2.0 - middle.1);
                    let long_x = (head[0] - foot[0]).abs() > (head[2] - foot[2]).abs();
                    if long_x { (middle.0, middle.1 + cz.signum() * 1.3) } else { (middle.0 + cx.signum() * 1.3, middle.1) }
                }
                None => to,
            }
        };
        match (here, there) {
            (Some((a, _)), t) if climbs(a).is_some() => {
                let from = climbs(a).expect("it was asked");
                let up = t.is_some_and(|t| t.0 == a && t.1 > from);
                stairs(a, from).map_or(flat(to), |s| flat(if up { s.1 } else { s.0 }))
            }
            // Down, towards a lower storey or out of the house.
            (Some((a, s)), t) if s > 0 && !t.is_some_and(|t| t.0 == a && t.1 >= s) => match stairs(a, s - 1) {
                Some((foot, head)) if begun(head, foot, 0.9) => flat(foot),
                Some((_, head)) => flat(head),
                None => flat(to),
            },
            (Some((a, s)), Some((b, t))) if a == b && s == t && s > 0 => round(a, s, flat(to)),
            (h, Some((b, t))) if t > 0 => {
                let s = h.filter(|h| h.0 == b).map_or(0, |h| h.1);
                match stairs(b, s) {
                    Some((foot, head)) if h.is_some_and(|h| h.0 == b) && begun(foot, head, 0.3) => flat(head),
                    Some((foot, _)) => if s > 0 { round(b, s, flat(foot)) } else { flat(foot) },
                    None => flat(to),
                }
            }
            _ => flat(to),
        }
    }

    fn go(&mut self, i: usize, way: f32, speed: f32) {
        // From above it comes down by the stairs, whatever it goes for.
        let f = &self.fighters[i];
        let (x, y, z) = (f.x, f.y, f.z);
        let way = if !self.in_works() && self.room_of([x, y + 0.1, z]).is_some_and(|(h, _)| y - self.houses[h].floor > 0.25) {
            let (tx, tz) = self.next_on_the_way(i, [x + way.sin() * 40.0, 0.0, z + way.cos() * 40.0]);
            (tx - x).atan2(tz - z)
        } else {
            way
        };
        if self.vaults_on(i) {
            return;
        }
        let Some(way) = self.goes_through_a_door(i, way) else { return };
        let side = self.fighters[i].turn_side;
        self.fighters[i].yaw += turn_between(self.fighters[i].yaw, way).clamp(-0.2, 0.2);
        if !self.walk(i, way, speed) {
            if self.over_it(i, way) {
                return;
            }
            self.walk(i, way + side * 1.5, speed);
            if self.rng.below(60) == 0 {
                self.fighters[i].turn_side = -side;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BattleConfig, StepInput};
    use super::*;

    fn duel(a: Level, b: Level, seed: u64) -> Option<usize> {
        let mut game = Battle::new(seed, BattleConfig { size_m: 200.0, bots: 2, first_wait_s: 600.0, bots_play: a, ..BattleConfig::default() });
        game.duel(a, b, 25.0 + (seed % 5) as f32 * 9.0)
    }

    #[test]
    fn a_higher_level_wins_more_duels() {
        for (low, high) in [(Level::Low, Level::Middle), (Level::Middle, Level::High)] {
            let ends: Vec<_> = (0..80).filter_map(|seed| duel(low, high, seed)).collect();
            let won = ends.iter().filter(|w| **w == 2).count();
            assert!(ends.len() > 60 && won * 100 > ends.len() * 58, "{high:?} against {low:?}: {won} of {}", ends.len());
        }
    }

    #[test]
    fn matches_of_every_level_come_to_an_end_by_themselves() {
        for level in [Level::Low, Level::Middle, Level::High, Level::Mixed] {
            let mut game = Battle::new(4, BattleConfig { size_m: 300.0, bots: 40, first_wait_s: 20.0, bots_play: level, ..BattleConfig::default() });
            for _ in 0..500 {
                if game.act(&[StepInput::wait(60)]).unwrap().over {
                    break;
                }
            }
            assert!(game.over(), "{level:?}");
        }
    }
}
