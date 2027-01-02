//! Rooms: one to four players stand ten to eighteen metres from a house and have too few rounds not to go in; somebody inside has heard them, or nobody is there.
//! Who wins, who is hit first, how long they stand where somebody inside could see them, and whether one of them ever fires at another. The same scene is played
//! with the rules for rooms (survivor/rooms_in.rs, rooms_together.rs) and without; the bots have theirs (bots_rooms.rs) in both, unless it is asked otherwise.
//!
//! The players are told people, ways and sounds. That is a diagnosis of the rules and no score of anybody's eyes.

use super::armour::Kit;
use super::bots::Known;
use super::kit::{Parts, LAMP, RAIL};
use super::senses::Senses;
use super::squad::Radio;
use super::survivor::with_others::play_together_and;
use super::survivor::{Survivor, Told};
use super::world::{heading, hits, Battle, LootKind, Zone};
use super::{BattleConfig, Level, STEPS_PER_S};

/// Near by a muzzle that goes across somebody is counted.
const SWEPT_M: f32 = 8.0;
/// So far from the door one is not there yet.
const READY_M: f32 = 6.5;
const SECONDS: u64 = 75;

#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub players: usize,
    /// How many wait inside; 0: the house is empty.
    pub inside: u32,
    pub dark: f32,
    /// The last of them has a drone with him.
    pub drone: bool,
    /// The bots do as they did before there were rules for rooms.
    pub old_bots: bool,
    /// They wait on the upper floor, and he stands in the room below.
    pub above: bool,
    /// The players are inside and the others come for them, so many seconds after it begins.
    pub holds: bool,
    pub late: u32,
    /// What those who come in have to throw, each of them: 0 as the seed has it, 1 nothing, 2 one that blinds, 3 one that kills.
    pub gives: u8,
}

impl Scene {
    /// One against one by day.
    pub const ONE: Scene = Scene { players: 1, inside: 1, dark: 0.0, drone: false, old_bots: false, above: false, holds: false, late: 0, gives: 0 };
}

impl Default for Scene {
    fn default() -> Self {
        Scene::ONE
    }
}

/// What came of it. Counts of all players together.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Came {
    pub seed: u64,
    pub won: bool,
    /// Part of them that lived.
    pub lived: f32,
    pub seconds: f32,
    /// Who was hit first: 1 somebody inside, -1 one of them, 0 nobody.
    pub first: i32,
    /// Seconds outside before an opening with a clear line to somebody inside.
    pub shown_s: f32,
    pub mates_hit: u32,
    pub mates_passed: u32,
    /// Times a muzzle went across one of them nearer than eight metres.
    pub swept: u32,
    /// Went in while another was not near the door yet.
    pub alone_in: u32,
    pub went_in: u32,
    pub stuns: u32,
    pub flown: u32,
    pub given_up: u32,
    /// Things thrown by those who are against the players, blasts that reached a player and what they took, and steps he was blinded for.
    pub thrown_at: u32,
    pub blasts: u32,
    pub blast_harm: f32,
    pub blinded: u32,
    /// What the players threw by a plan, off a wall, and how often it came within three metres of one of them with nothing between.
    pub planned: u32,
    pub off_walls: u32,
    /// Of what those who come in threw: how much burst, and how often that shook who holds the room: he has left his place by a metre, is blind, or hurt.
    pub bursts: u32,
    pub shaken: u32,
    /// Everybody went from corner to corner, of an empty house.
    pub cleared: bool,
}

pub fn rules(scene: Scene) -> BattleConfig {
    BattleConfig { size_m: 400.0, bots: scene.players as u32 - 1 + scene.inside.max(1), bots_play: Level::High, like: false, streamed: false, dark: scene.dark, rooms: !scene.old_bots, ..BattleConfig::field() }
}

fn arms(b: &mut Battle, i: usize, spare: u32) {
    let f = &mut b.fighters[i];
    (f.armed, f.gun, f.mag, f.spare, f.medkits, f.pitch, f.health) = (true, 0, 30, spare, 1, 0.0, 100.0);
    f.kit.parts = Parts::default().with(RAIL, LAMP);
    for kind in [LootKind::Helmet, LootKind::Vest] {
        f.puts(kind, Some(Kit::new(kind, 2)));
    }
    f.stays_put();
}

/// Who can be seen, for a drill in which no picture is drawn: to paint everybody to count his points takes two to ten tenths of a second each time. Lines go to nine
/// places of everybody, and he is aimed at as the painter's count has it, a third of the way down what shows of him.
pub(super) fn shown_by_lines(game: &Battle, eye: [f32; 3]) -> Vec<super::senses::Shown> {
    let mut all = Vec::new();
    let arms = game.worn_camera().and_then(|pose| game.arms_before(&pose));
    // His own gun and hands stand before much of it.
    let free = |p: &[f32; 3]| arms.as_ref().is_none_or(|a| super::senses::pixel_of(game, *p).is_some_and(|(x, y, _)| !a.covers(x, y)));
    for (who, f) in game.fighters.iter().enumerate().filter(|(i, f)| *i != game.me && f.alive) {
        let (dx, dz) = (f.x - eye[0], f.z - eye[2]);
        let (far, head) = (dx.hypot(dz).max(0.1), f.eye());
        if far > super::senses::PEOPLE_M || game.is_lost_in_the_dark(game.me, who) || game.smoke_hides(game.me, eye, f.chest()) || game.in_the_green(eye, f) {
            continue;
        }
        let places = [1.06f32, 0.66, 0.2].into_iter().flat_map(|part| [-0.2f32, 0.0, 0.2].map(|aside| {
            let lean = if part > 0.5 { 1.0 } else { 0.0 };
            [f.x + (head[0] - f.x) * lean + dz / far * aside, f.y + (head[1] - f.y) * part, f.z + (head[2] - f.z) * lean - dx / far * aside]
        }));
        let seen: Vec<[f32; 3]> = places.filter(|p| !game.blocked(eye, *p) && free(p)).collect();
        let Some(top) = seen.iter().map(|p| p[1]).max_by(f32::total_cmp) else { continue };
        let low = seen.iter().map(|p| p[1]).fold(top, f32::min);
        let n = seen.len() as f32;
        let at = [seen.iter().map(|p| p[0]).sum::<f32>() / n, top - 0.33 * (top - low), seen.iter().map(|p| p[2]).sum::<f32>() / n];
        if let Some((x, y, metres)) = super::senses::pixel_of(game, at) {
            all.push(super::senses::Shown { who, x, y, metres, points: 40, part: n / 9.0 });
        }
    }
    all
}

/// The scene of a seed. None: its island has no house with room before it.
pub fn set(seed: u64, scene: Scene) -> Option<(Battle, usize)> {
    let mut b = Battle::new(seed ^ 0x726f_6f6d, rules(scene));
    (b.config.like, b.goes_on, b.air) = (true, true, None);
    let whole = Zone { x: 200.0, z: 200.0, r: 260.0 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    b.loot.clear();
    b.lying.clear();
    b.cars.clear();
    let n = scene.players;
    let middle = |h: &super::rooms::House| ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
    let found = (0..3000).find_map(|_| {
        let which = b.dice(0.0, b.houses.len() as f32 - 0.01) as usize;
        let home = b.houses[which].clone();
        if !home.openings.iter().any(|o| !o.window) || scene.above && home.storeys < 2 {
            return None;
        }
        let m = middle(&home);
        let (a, off) = (b.dice(-3.1, 3.1), b.dice(10.0, 18.0));
        // So far from its wall.
        let d = (a.sin(), a.cos());
        let wall = ((home.hi[0] - home.lo[0]) / 2.0 / d.0.abs().max(1e-3)).min((home.hi[1] - home.lo[1]) / 2.0 / d.1.abs().max(1e-3));
        let me = (m.0 + d.0 * (off + wall), m.1 + d.1 * (off + wall));
        let on = |p: (f32, f32)| (12.0..388.0).contains(&p.0) && (12.0..388.0).contains(&p.1) && b.land.height(p.0, p.1) > 0.8 && b.free(p.0, p.1);
        let nearest = b.houses.iter().enumerate().min_by(|x, y| { let far = |h: &super::rooms::House| (middle(h).0 - me.0).hypot(middle(h).1 - me.1); far(x.1).total_cmp(&far(y.1)) })?.0;
        (on(me) && nearest == which).then_some((which, me, a))
    });
    let (which, me, a) = found?;
    let home = b.houses[which].clone();
    b.set_down(me.0, me.1, a + std::f32::consts::PI);
    let up = if scene.above { super::rooms::STOREY } else { 0.0 };
    if scene.above {
        // Just inside of a door, with his back to it.
        let door = *home.openings.iter().find(|o| !o.window)?;
        b.set_down(door.at[0] - door.out.sin(), door.at[2] - door.out.cos(), door.out + std::f32::consts::PI);
        b.fighters[0].y = b.support(b.fighters[0].x, b.fighters[0].z, home.floor + 0.1);
    }
    let me = (b.fighters[0].x, b.fighters[0].z);
    arms(&mut b, 0, 50);
    b.seats_for(n);
    // Each a place of his own: they are set down beside the first without a look at each other.
    for i in 1..n {
        let spot = (0..200).map(|k| (k as f32 * 2.4, 1.6 + k as f32 * 0.05)).map(|(a, far)| (me.0 + a.sin() * far, me.1 + a.cos() * far)).find(|p| b.free(p.0, p.1) && (b.land.height(p.0, p.1) - b.land.height(me.0, me.1)).abs() < 1.0 && (0..i).all(|j| (b.fighters[j].x - p.0).hypot(b.fighters[j].z - p.1) > 1.5))?;
        b.stand(i, spot, 0);
        b.fighters[i].stays_put();
    }
    for i in 0..n {
        (b.fighters[i].stuns, b.fighters[i].side) = (u32::from(seed % 2 == 0 && i == 0), u8::from(n > 1));
    }
    if scene.drone {
        // By day a bare camera, by night one for the night.
        (b.fighters[n - 1].kit.pack.drone, b.fighters[n - 1].kit.pack.left) = (if scene.dark > 0.5 { 4 } else { 1 }, super::drone::LASTS);
    }
    let mut at: Vec<(f32, f32)> = Vec::new();
    for i in n..b.fighters.len() {
        if scene.inside == 0 {
            b.fighters[i].alive = false;
            continue;
        }
        let places: Vec<(f32, f32)> = (0..300).map(|_| (b.dice(home.lo[0] + 0.8, home.hi[0] - 0.8), b.dice(home.lo[1] + 0.8, home.hi[1] - 0.8))).collect();
        let spot = places.into_iter().find(|p| at.iter().all(|q| (p.0 - q.0).hypot(p.1 - q.1) > 1.5) && b.room_for([p.0, home.floor + up, p.1]) && (b.support(p.0, p.1, home.floor + up + 0.1) - home.floor - up).abs() < 0.3)?;
        at.push(spot);
        b.stand(i, spot, 0);
        b.fighters[i].y = b.support(spot.0, spot.1, home.floor + up + 0.1);
        arms(&mut b, i, 90);
        // They have heard him come.
        let wrong = (b.dice(-3.0, 3.0), b.dice(-3.0, 3.0));
        let f = &mut b.fighters[i];
        (f.yaw, f.goal, f.goal_y) = ((me.0 - spot.0).atan2(me.1 - spot.1), spot, home.floor + up);
        f.side = 9;
        f.mind.habits = Level::High.habits();
        f.mind.known = Some(Known { who: 0, at: (me.0 + wrong.0, me.1 + wrong.1), step: 0, seen: false });
    }
    let comes = if scene.holds { n..b.fighters.len() } else { 0..n };
    if scene.gives > 0 {
        b.fighters[comes].iter_mut().for_each(|f| (f.stuns, f.grenades) = (u32::from(scene.gives == 2), u32::from(scene.gives == 3)));
    }
    // The other side may have something to throw as well.
    if scene.gives > 9 {
        let (gives, n_) = (scene.gives, n);
        b.fighters.iter_mut().enumerate().for_each(|(i, f)| { let g = if (i < n_) != scene.holds { gives % 10 } else { gives / 10 }; (f.stuns, f.grenades) = (u32::from(g == 2), u32::from(g == 3)); });
    }
    if scene.holds {
        // They change places.
        for i in 0..n.min(at.len()) {
            let j = n + i;
            let ((x, y, z), (ox, oy, oz)) = ((b.fighters[j].x, b.fighters[j].y, b.fighters[j].z), (b.fighters[i].x, b.fighters[i].y, b.fighters[i].z));
            let yaw = (ox - x).atan2(oz - z);
            (b.fighters[i].x, b.fighters[i].y, b.fighters[i].z, b.fighters[i].yaw) = (x, y, z, yaw);
            (b.fighters[j].x, b.fighters[j].y, b.fighters[j].z, b.fighters[j].yaw) = (ox, oy, oz, yaw + std::f32::consts::PI);
            (b.fighters[j].goal, b.fighters[j].goal_y) = ((x, z), y);
            b.fighters[i].stays_put();
            b.fighters[j].stays_put();
        }
        for j in n..b.fighters.len() {
            let he = (b.fighters[(j - n) % n].x, b.fighters[(j - n) % n].z);
            let wrong = (b.dice(-1.5, 1.5), b.dice(-1.5, 1.5));
            b.fighters[j].mind.known = Some(Known { who: (j - n) % n, at: (he.0 + wrong.0, he.1 + wrong.1), step: 0, seen: false });
        }
    }
    Some((b, which))
}

/// Everything of one step that is counted.
struct Counter {
    which: usize,
    players: usize,
    came: Came,
    health: Vec<f32>,
    inside: Vec<bool>,
    was_over: Vec<bool>,
    yaws: Vec<f32>,
    in_for: u32,
    goals: Vec<(f32, f32)>,
    holds: bool,
    /// What those who come in have in the air, and how the others stood when it left the hand.
    air: usize,
    stood: Vec<(f32, f32, f32)>,
}

impl Counter {
    fn counts(&mut self, b: &mut Battle, blind: bool, all: &mut [Survivor]) {
        let each = 1.0 / STEPS_PER_S as f32;
        let n = self.players;
        let (come, stay) = if self.holds { (n..b.fighters.len(), 0..n) } else { (0..n, n..b.fighters.len()) };
        let air = b.flying.iter().filter(|g| come.contains(&g.by)).count();
        if air > self.air || self.stood.len() != stay.len() {
            self.stood = b.fighters[stay.clone()].iter().map(|f| (f.x, f.z, f.health)).collect();
        } else if air < self.air {
            self.came.bursts += 1;
            self.came.shaken += u32::from(b.fighters[stay.clone()].iter().zip(&self.stood).any(|(f, s)| s.2 > 0.0 && (f.blind > 0 || f.health < s.2 || (f.x - s.0).hypot(f.z - s.1) > 1.0)));
        }
        self.air = air;
        let home = b.houses[self.which].clone();
        if self.came.first == 0 {
            let hurt = |r: std::ops::Range<usize>| r.into_iter().any(|i| b.fighters[i].health < self.health[i]);
            self.came.first = if hurt(0..n) { -1 } else { i32::from(hurt(n..b.fighters.len())) };
        }
        for i in 0..b.fighters.len() {
            self.health[i] = b.fighters[i].health;
        }
        // Who waits in a house has his reason to stay there.
        for i in n..b.fighters.len() {
            if b.fighters[i].mind.known.is_none() && !self.holds {
                b.fighters[i].goal = self.goals[i - n];
            }
        }
        for k in 0..n {
            let f = &b.fighters[k];
            if !f.alive {
                continue;
            }
            self.came.blinded += u32::from(f.blind > 0);
            let (eye, chest) = (f.eye(), f.chest());
            let room = b.room_of([f.x, f.y + 0.1, f.z]);
            let out = room.is_none_or(|r| r.0 != self.which);
            let near = (f.x - (home.lo[0] + home.hi[0]) / 2.0).hypot(f.z - (home.lo[1] + home.hi[1]) / 2.0) < 22.0;
            let sees = |j: usize| b.fighters[j].alive && b.room_of([b.fighters[j].x, b.fighters[j].y + 0.1, b.fighters[j].z]).is_some_and(|r| r.0 == self.which) && !b.blocked(b.fighters[j].eye(), chest);
            if out && near && (n..b.fighters.len()).any(sees) {
                self.came.shown_s += each;
            }
            let others: Vec<usize> = (0..n).filter(|j| *j != k && b.fighters[*j].alive).collect();
            if !out && !self.inside[k] {
                self.came.went_in += 1;
                let late = |j: usize| !self.inside[j] && home.openings.iter().filter(|o| !o.window).all(|o| (o.at[0] - b.fighters[j].x).hypot(o.at[2] - b.fighters[j].z) > READY_M);
                self.came.alone_in += u32::from(others.iter().any(|j| late(*j)));
            }
            self.inside[k] |= !out;
            // Where his rifle points, unless he has the box in his hands.
            let d = heading(f.yaw, f.pitch);
            let over = !f.kit.pack.flies && others.iter().any(|j| hits(eye, d, &b.fighters[*j]).is_some_and(|(t, _)| t < SWEPT_M && b.first_solid(eye, d, t) >= t - 0.01));
            if over && !self.was_over[k] && std::env::var_os("BATTLE_MATES").is_some() {
                let far = others.iter().filter_map(|j| hits(eye, d, &b.fighters[*j])).map(|h| h.0).fold(99.0, f32::min);
                eprintln!("[BATTLE SWEEPS] seed {} t{} {k} {} far {far:.1} up {:.2} turns {:.2} goes {}", b.seed ^ 0x726f_6f6d, b.step, all[k].rooms.says().split(' ').next().unwrap_or(""), f.pitch, f.yaw - self.yaws[k], f.moving);
            }
            self.came.swept += u32::from(over && !self.was_over[k]);
            self.was_over[k] = over;
            self.yaws[k] = b.fighters[k].yaw;
            if blind && (b.step + k as u64) % 6 == 0 {
                let light = b.light_at(eye);
                all[k].knows_the_light(light);
            }
        }
        // Of an empty house: somebody has been in it for a while.
        self.in_for += u32::from((0..n).any(|k| b.fighters[k].alive && self.inside[k]));
    }
}

fn blind_of(told: Told) -> bool {
    told.people && told.ways && told.things
}

/// Plays it until one side is down, or, where nobody is, until they have been in there; 75 s at most.
pub fn play(scene: Scene, b: Battle, which: usize, by_rules: bool, senses: &mut dyn Senses, told: Told, trace: bool) -> Result<Came, String> {
    play_and(scene, b, which, by_rules, senses, told, trace, &mut |_, _| {})
}

#[allow(clippy::too_many_arguments)]
pub fn play_and(scene: Scene, mut b: Battle, which: usize, by_rules: bool, senses: &mut dyn Senses, told: Told, trace: bool, each: super::survivor::with_others::Each) -> Result<Came, String> {
    let n = scene.players;
    let mut all: Vec<Survivor> = (0..n).map(|_| Survivor::of(&b.config)).collect();
    // No pictures are painted here, so it takes none to look for cover in the open either, with the rules for rooms or without.
    all.iter_mut().for_each(|p| (p.rooms.on, p.behind.told) = (by_rules, blind_of(told)));
    if scene.above || scene.holds {
        all.iter_mut().for_each(Survivor::stands_inside);
    }
    // Those who come stand where they are until it is time.
    let (late, stand) = (scene.late as u64 * u64::from(STEPS_PER_S), b.fighters[n..].to_vec());
    let count = b.fighters.len();
    let mut c = Counter { which, players: n, came: Came { seed: b.seed, ..Came::default() }, health: b.fighters.iter().map(|f| f.health).collect(), inside: vec![false; n], was_over: vec![false; n], yaws: vec![0.0; n], in_for: 0, holds: scene.holds, air: 0, stood: Vec::new(), goals: (n..count).map(|i| (b.fighters[i].x, b.fighters[i].z)).collect() };
    if !scene.holds && scene.gives > 0 {
        all.iter_mut().for_each(|p| p.rooms.knows_of_him = true);
    }
    let mut radio = Radio::new(b.seed, true);
    let blind = blind_of(told);
    let (mut over_at, begun) = (None, std::time::Instant::now());
    play_together_and(&mut b, &mut all, senses, &mut radio, (SECONDS + u64::from(scene.late)) * u64::from(STEPS_PER_S), told, trace, &mut |b, all| {
        each(b, all);
        if scene.holds {
            let now = b.step;
            for (j, was) in stand.iter().enumerate() {
                let he = (b.fighters[j % n].x, b.fighters[j % n].z);
                let f = &mut b.fighters[n + j];
                if now <= late {
                    *f = was.clone();
                    f.stays_put();
                    f.mind.known = f.mind.known.map(|k| Known { step: now.saturating_sub(40), ..k });
                } else if f.alive && f.mind.known.is_none() {
                    // They know that somebody is in there.
                    f.mind.known = Some(Known { who: j % n, at: he, step: now, seen: false });
                }
            }
        }
        if over_at.is_some() {
            return;
        }
        c.counts(b, blind, all);
        let (here, there) = ((0..n).any(|i| b.fighters[i].alive), (n..count).any(|i| b.fighters[i].alive));
        let done = scene.inside == 0 && if by_rules { all.iter().any(|p| p.rooms.clear_at.is_some()) } else { c.in_for > 4 * STEPS_PER_S };
        if !here || scene.inside > 0 && !there || done {
            over_at = Some(b.step);
            c.came.cleared = done;
            c.came.lived = (0..n).filter(|i| b.fighters[*i].alive).count() as f32 / n as f32;
            // Nothing more is to come: the match ends with the step.
            b.ends_here();
        }
    })?;
    if std::env::var_os("BATTLE_SPENT").is_some() {
        // Where the time of the machine goes: looking, listening and deciding, of all the rest.
        all.iter().for_each(|p| eprintln!("[BATTLE SPENT] {} looks, ms {:?} of {:.0} in all", p.spent.len(), p.spent.iter().fold([0.0f32; 3], |a, s| [a[0] + s[0], a[1] + s[1], a[2] + s[2]]), begun.elapsed().as_secs_f32() * 1000.0));
    }
    let mut came = c.came;
    came.thrown_at = (n..count).map(|j| (stand[j - n].stuns + stand[j - n].grenades).saturating_sub(b.fighters[j].stuns + b.fighters[j].grenades)).sum();
    came.seconds = over_at.unwrap_or(b.step) as f32 / STEPS_PER_S as f32;
    if over_at.is_none() {
        came.lived = (0..n).filter(|i| b.fighters[*i].alive).count() as f32 / n as f32;
    }
    came.won = scene.inside > 0 && came.lived > 0.0 && (n..count).all(|i| !b.fighters[i].alive);
    for k in 0..n {
        b.sits(k);
        let blasts: Vec<f32> = b.truth().under_fire.iter().filter(|u| u.who >= n && u.what == "blast").map(|u| u.harm).collect();
        (came.blasts, came.blast_harm) = (came.blasts + blasts.len() as u32, came.blast_harm + blasts.iter().sum::<f32>());
        let by_mates: Vec<_> = b.truth().under_fire.into_iter().filter(|u| u.who < n && u.who != k).collect();
        if std::env::var_os("BATTLE_MATES").is_some() {
            by_mates.iter().filter(|u| u.what == "hit" || u.misses < 0.5).for_each(|u| eprintln!("[BATTLE MATES] seed {} t{} {} {} {k}, {:.1} m off, {:.2} beside", b.seed ^ 0x726f_6f6d, u.step, u.who, u.what, u.far, u.misses));
        }
        came.mates_hit += by_mates.iter().filter(|u| u.what == "hit").count() as u32;
        came.mates_passed += by_mates.iter().filter(|u| u.what == "by" && u.misses < 0.5).count() as u32;
        let did = all[k].rooms.did;
        (came.stuns, came.flown, came.given_up) = (came.stuns + did.stuns, came.flown + did.flown, came.given_up + did.given_up);
        (came.planned, came.off_walls) = (came.planned + did.planned, came.off_walls + did.off_walls);
    }
    Ok(came)
}

#[cfg(test)]
mod tests {
    use super::super::senses::Numb;
    use super::*;

    const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };

    fn came(scene: Scene, seeds: std::ops::Range<u64>, by_rules: bool) -> Vec<Came> {
        seeds.filter_map(|s| set(s, scene)).map(|(b, h)| play(scene, b, h, by_rules, &mut Numb, ALL, false).unwrap()).collect()
    }

    #[test]
    fn an_empty_house_is_seen_through_and_takes_no_minute() {
        let all = came(Scene { players: 1, inside: 0, dark: 0.0, drone: false, old_bots: false, above: false, ..Scene::default() }, 980_501..980_507, true);
        println!("{all:?}");
        assert!(all.len() >= 4 && all.iter().filter(|c| c.cleared && c.seconds < 45.0).count() * 4 >= all.len() * 3);
    }

    #[test]
    fn the_drone_goes_in_by_the_door_first_and_shows_who_is_there() {
        let scene = Scene { players: 1, inside: 1, dark: 0.0, drone: true, old_bots: false, above: false, ..Scene::default() };
        let (mut all, mut in_the_room, mut shown, mut went_before) = (0, 0, 0, 0);
        for seed in 980_501..980_519 {
            let Some((b, house)) = set(seed, scene) else { continue };
            let (mut was_in, mut saw, mut early) = (false, false, false);
            let came = play_and(scene, b, house, true, &mut Numb, ALL, false, &mut |b, _| {
                if let Some(d) = b.sees_from_above() {
                    was_in |= b.room_of(d.at).is_some_and(|r| r.0 == house);
                    saw |= super::super::survivor::rooms_drone::told_from_above(b).is_some_and(|p| !p.is_empty());
                    early |= b.room_of([b.player().x, b.player().y + 0.1, b.player().z]).is_some();
                }
            }).unwrap();
            if came.flown > 0 {
                (all, in_the_room, shown, went_before) = (all + 1, in_the_room + u32::from(was_in), shown + u32::from(saw), went_before + u32::from(early));
            }
        }
        println!("{in_the_room} of {all} were in the room, {shown} showed him");
        assert!(all >= 5 && in_the_room * 10 >= all * 6 && shown * 10 >= all * 5 && went_before == 0);
    }

    #[test]
    fn in_a_squad_nobody_hits_another() {
        let all = came(Scene { players: 4, inside: 3, dark: 0.0, drone: false, old_bots: false, above: false, ..Scene::default() }, 980_501..980_507, true);
        println!("{all:?}");
        assert!(all.iter().map(|c| c.mates_hit).sum::<u32>() == 0);
    }
}
