//! What a rifle does to whoever holds it, by the closer look: every gun climbs and wanders in its own way, the aim drifts, a held breath stills it
//! for a while, and arms and legs tire. The law is the same for the player and for the bots; what differs is how well they aim.
//!
//! **Where the numbers come from** (read 2026-12-30): the community wiki pubg.wiki.gg, pages M416, AKM, UMP45, SKS and SLR, which keep the values of
//! an old state of the game's data (22.2.8.1) without saying in what units. So only what stands beside each other there is taken: which gun goes how
//! much farther to the side than another, what crouching and lying take off, what part of a climb comes back. How many radians that is, is assumed.
//! The original has a breath to hold (left shift, a small sign of lungs) and, as far as anything published says, no limit to running on land and no
//! tiring arms: both of these are our own, and each has a switch.

use super::player::Signs;
use super::senses::{Look, Sight, SightKind};
use super::view::{FRAME_H, FRAME_W};
use super::world::{turn_between, Battle, Fighter};
use super::{real, Repeat, StepInput, RAD_PER_COUNT, STEP_S, STEPS_PER_S};
use crate::render::GameFrame;

/// What one gun does to the hands.
#[derive(Clone, Copy, Debug)]
pub struct Kick {
    /// Radians a round, in the middle of a burst of somebody who stands. Assumed: the M416 has what every gun had before; the UMP45 has the part of
    /// it that "value climb" times "pattern scale" of the tables gives (0.20 x 1.10 against 0.70 x 0.70); by the same product the AKM would climb
    /// no more than the M416 (0.65 x 0.73), but its limit is higher (8 against 7) and everybody who writes about it calls it hard to hold.
    pub climbs: f32,
    /// Radians to a side at most. Published are the limits, 0.75, 0.60 and 0.30, and the speeds, 10, 12 and 12: their product goes in, in units of
    /// 0.0003 (assumed). Of the SLR there is nothing; the SKS has 0.65 at 6, and the SLR kicks harder (assumed: twice that).
    pub aside: f32,
    /// "Horizontal tendency": -0.10 of the way, to the left. The UMP45 has none.
    pub leans: f32,
    /// The part of a climb that comes back by itself, "vertical recovery modifier", and how fast, "recovery speed": taken as a part a second.
    pub returns: f32,
    pub settles: f32,
    /// What is left of it standing, crouched and lying. Published; for the SLR only that of who lies is, crouched is the SKS's.
    pub stance: [f32; 3],
}

/// In the order of [`real::GUNS`]: M416, AKM, UMP45, SLR.
pub const KICKS: [Kick; 4] = [
    Kick { climbs: 0.0045, aside: 0.00225, leans: -0.10, returns: 0.50, settles: 6.0, stance: [1.0, 0.80, 0.60] },
    Kick { climbs: 0.0065, aside: 0.00216, leans: -0.10, returns: 0.55, settles: 6.0, stance: [1.0, 0.84, 0.60] },
    Kick { climbs: 0.0020, aside: 0.00108, leans: 0.0, returns: 0.50, settles: 5.0, stance: [1.0, 0.80, 0.70] },
    Kick { climbs: 0.0130, aside: 0.00234, leans: -0.10, returns: 0.55, settles: 6.0, stance: [1.0, 0.80, 0.70] },
];

/// The first round jumps, the next ones climb less, then it goes on evenly. Assumed: the curve itself is not published.
const PATTERN: [f32; 5] = [1.45, 0.75, 0.85, 0.95, 1.05];
/// So much of the way to the side is the gun's own and the same every time; the rest falls as it likes. Assumed.
const OWN_WAY: f32 = 0.65;
/// So many steps after a round should have followed the next one is the first of a new burst.
const NEW_BURST: u64 = 5;

/// How far the aim drifts from its middle, standing with the rifle at the shoulder (radians). Assumed. What crouching, lying and walking make of it
/// is published for all these guns alike: 0.50, 0.20, 1.50.
const SWAY: f32 = 0.0030;
const SWAYS: [f32; 3] = [1.0, 0.5, 0.2];
const SWAYS_WALKING: f32 = 1.5;
/// Through a scope, after a long run, with tired arms and out of breath: so many times as far at most. Assumed.
const SWAYS_SCOPED: f32 = 1.5;
const SWAYS_PUFFED: f32 = 2.0;
const SWAYS_TIRED: f32 = 2.5;
const SWAYS_GASPING: f32 = 2.0;
/// What a held breath leaves of it.
const SWAYS_HELD: f32 = 0.1;

/// Seconds a breath can be held, until it is all back, and the part that has to be back before the next. For aiming nobody publishes any; of diving
/// the wiki says 20 and 9 s. The six are assumed.
const BREATH_S: f32 = 6.0;
const BREATH_BACK_S: f32 = 9.0;
const BREATH_AGAIN: f32 = 0.5;

/// Seconds rested arms hold a rifle at the shoulder, standing still, and seconds until they are rested again. Assumed, all of it.
const ARMS_S: f32 = 25.0;
const ARMS_BACK_S: f32 = 12.0;
const ARMS_SIGHTS: f32 = 1.4;
const ARMS_WALKING: f32 = 1.5;
const ARMS_STANCE: [f32; 3] = [1.0, 0.6, 0.15];
const ARMS_RESTING: f32 = 0.15;
/// Below this part one feels it; steps by which the rifle then comes up later, at most.
const ARMS_LOW: f32 = 0.35;
/// Seconds for a rifle from where it hangs to where he looks, with rested arms, and until it has sunk again. Assumed: trained shooters need a quarter to half a second.
const BRINGS_S: f32 = 0.28;
const SINKS_S: f32 = 0.6;
const HASTY: f32 = 9.0;
const ARMS_LATE: f32 = 9.0;

/// Seconds of a sprint, and until all of it is back standing and going. Assumed. Below the last part whoever ran himself out cannot sprint.
pub const LEGS_S: f32 = 16.0;
const LEGS_BACK_S: f32 = 14.0;
const LEGS_BACK_GOING_S: f32 = 18.0;
const LEGS_AGAIN: f32 = 0.25;
/// A leap over a sill or a wall.
const LEGS_LEAP: f32 = 0.06;
/// Faster than this is a sprint: the old bots run at 6.2 m/s, whoever goes steadily at 4.7.
const SPRINTS_FROM: f32 = real::SPEED[0] + 0.3;

/// From here on a bot takes the sights, and holds its breath. Assumed.
const BOTS_SIGHTS_M: f32 = 25.0;
const BOTS_BREATH_M: f32 = 50.0;
/// What is left after a step of the climb a bot has not drawn down yet.
const BOTS_HAND: f32 = 0.85;
/// Their rounds stray by their stance and pace now as those of the player do, and from the sights that is less than what they had. With their own error as
/// it was, the high ones won 54 of 100 told duels instead of 46 (192 seeds); so much wider it is as before, and the island empties as it did either way.
pub(super) const BOTS_AIM: f32 = 1.25;

/// Of everybody: how rested he is and what his rifle does just now.
#[derive(Clone, Copy, Debug)]
pub struct Arms {
    /// 1 rested, 0 at the end of his strength.
    pub arms: f32,
    pub legs: f32,
    pub breath: f32,
    /// He wants to hold his breath in this step; and he let it go and has to fetch it first.
    pub(super) holds: bool,
    gasps: bool,
    /// He ran himself out.
    pub(super) spent: bool,
    ran: bool,
    /// How much he pants from running, 0 to 1.
    puffs: f32,
    /// Steps his rifle has been up; he looks through its sights; it lies on something.
    up_for: u32,
    /// 0 hanging, 1 on what he looks at: the rifle has a weight and takes a moment to get there.
    brought: f32,
    pub(super) sights: bool,
    rests: bool,
    /// Rounds of this burst and when the last one went.
    round: u32,
    pub(super) last: u64,
    /// Of the climb so much will still come back: to the right, up.
    owed: [f32; 2],
    /// Of a bot: so far beside its aim the rifle points from its own rounds.
    hangs: [f32; 2],
    /// How far the drift has carried the aim from its middle.
    drift: [f32; 2],
    wide: f32,
}

impl Default for Arms {
    fn default() -> Self {
        Arms { arms: 1.0, legs: 1.0, breath: 1.0, holds: false, gasps: false, spent: false, ran: false, puffs: 0.0, up_for: 0, brought: 0.0, sights: false, rests: false, round: 0, last: 0, owed: [0.0; 2], hangs: [0.0; 2], drift: [0.0; 2], wide: 0.0 }
    }
}

impl Arms {
    fn tired(&self) -> f32 {
        ((ARMS_LOW - self.arms) / ARMS_LOW).max(0.0)
    }

    /// How much he pants, 0 to 1: it shows.
    pub(super) fn puffs(&self) -> f32 {
        self.puffs
    }

    /// Steps by which tired arms bring the rifle up later.
    pub(super) fn late(&self) -> u32 {
        (self.tired() * ARMS_LATE).round() as u32
    }

    /// The rifle is where he wants it at the shoulder.
    pub(super) fn is_up(&self) -> bool {
        self.up_for >= self.late()
    }

    /// How much farther than from the shoulder his rounds go while the rifle still comes up: who fires before it is there fires into the ground or the wall.
    pub(super) fn hasty(&self, inertia: bool) -> f32 {
        if inertia { 1.0 + HASTY * (1.0 - self.brought) } else { 1.0 }
    }

    /// Waiting with the rifle up: as long as the arms can, and again when they have rested. At a sound he takes it up with what he has left.
    pub(super) fn can_wait_up(&self, heard: bool) -> bool {
        self.arms > if heard { 0.08 } else if self.brought > 0.5 { 0.3 } else { 0.8 }
    }

    /// How fast the rifle comes up, of what rested arms can.
    pub(super) fn quick(&self) -> f32 {
        1.0 / (1.0 + self.tired())
    }

    /// The mouse draws the rifle down itself: that much need not come back any more.
    pub(super) fn drawn_down(&mut self, by: f32) {
        if by > 0.0 {
            self.owed[1] = (self.owed[1] - by).max(0.0);
        }
    }
}

/// The path to the side a gun always takes, -1 to 1, by the number of the round.
fn own_way(gun: usize, round: u32) -> f32 {
    let (t, of) = (round as f32, gun as f32 * 1.7);
    0.7 * (t * 0.62 + of).sin() + 0.3 * (t * 1.37 + of * 2.0).cos()
}

/// A smooth wander, -1 to 1 to the right and up, never the same for two fighters.
fn wander(step: u64, who: usize) -> [f32; 2] {
    let (t, of) = (step as f32 * STEP_S, who as f32 * 2.399);
    [0.65 * (t * 1.3 + of).sin() + 0.35 * (t * 2.9 + of * 3.0).sin(), 0.65 * (t * 1.7 + of * 2.0).sin() + 0.35 * (t * 3.7 + of).sin()]
}

impl Battle {
    /// One round has gone: the rifle jumps.
    pub(super) fn kicks(&mut self, i: usize) {
        let (dice, now) = ([self.rng.range_f32(-1.0, 1.0), self.rng.range_f32(-1.0, 1.0)], self.step);
        let f = &mut self.fighters[i];
        let (gun, kick, does) = (f.gun as usize, KICKS[f.gun as usize % KICKS.len()], f.does());
        let a = &mut f.arms;
        a.round = if a.last > 0 && now - a.last <= real::GUNS[gun].every.ceil() as u64 + NEW_BURST { a.round + 1 } else { 0 };
        a.last = now;
        let low = kick.stance[f.stance];
        let up = kick.climbs * does.climbs * if a.round == 0 { does.jumps } else { 1.0 } * low * PATTERN[(a.round as usize).min(PATTERN.len() - 1)] * (1.0 + 0.12 * dice[0]);
        let aside = kick.aside * does.aside * low * (OWN_WAY * own_way(gun, a.round) + (1.0 - OWN_WAY) * dice[1] + kick.leans);
        a.owed = [a.owed[0] + aside * kick.returns, a.owed[1] + up * kick.returns];
        if i == self.me {
            (f.yaw, f.pitch) = (f.yaw + aside, (f.pitch + up).min(1.3));
        } else {
            a.hangs = [a.hangs[0] + aside, a.hangs[1] + up];
        }
    }

    /// Where the rifle of a bot points beside what it aims at. The player's own view has all of it in it.
    pub(super) fn points_beside(&self, i: usize) -> [f32; 2] {
        let a = &self.fighters[i].arms;
        if i == self.me { [0.0; 2] } else { [a.hangs[0] + a.drift[0], a.hangs[1] + a.drift[1]] }
    }

    /// The spread of a bot, by the same table as that of the player: from the sights when he is far, by its stance and its pace.
    pub(super) fn strays_of(&mut self, i: usize, far: f32) -> f32 {
        let pace = match self.goes(i) { None => 1.0, Some((_, fast)) if fast > SPRINTS_FROM => super::world::RUNNING, _ => super::world::WALKING };
        let blind = self.blind_strays(i);
        let (f, sights) = (&mut self.fighters[i], far > BOTS_SIGHTS_M);
        (f.arms.sights, f.arms.holds) = (sights, far > BOTS_BREATH_M);
        let up = f.arms.is_up();
        let (does, through) = (f.does(), sights && f.arms.up_for > f.sights_up() + f.arms.late());
        let blind = blind * f.arms.hasty(self.config.inertia);
        super::world::STRAYS[if through { 2 } else if up { 1 } else { 0 }] * super::world::STEADY[f.stance] * pace * does.strays * if through { 1.0 } else { does.blind } * blind
    }

    /// As fast as his legs still carry him. A sprint is written down for [`Battle::tires`].
    pub(super) fn legs_allow(&mut self, i: usize, speed: f32) -> f32 {
        let f = &mut self.fighters[i];
        if !self.config.legs_tire || speed <= SPRINTS_FROM || f.swims {
            return speed;
        }
        if f.arms.spent {
            return real::SPEED[0];
        }
        f.arms.ran = true;
        speed
    }

    pub(super) fn leapt(&mut self, i: usize) {
        if self.config.legs_tire {
            let a = &mut self.fighters[i].arms;
            a.legs = (a.legs - LEGS_LEAP).max(0.0);
        }
    }

    /// The fore-end lies on a sill or a low wall: something stands before him under the rifle and nothing over it.
    fn has_a_rest(&self, f: &Fighter) -> bool {
        let (eye, d) = (f.eye(), [f.yaw.sin(), 0.0, f.yaw.cos()]);
        // As low as he can bend to it.
        self.first_solid([eye[0], (eye[1] - 0.75).max(f.y + 0.15), eye[2]], d, 1.0) < 0.9 && self.first_solid([eye[0], eye[1] - 0.05, eye[2]], d, 1.6) > 1.5
    }

    /// One step of arms, legs, breath and drift of somebody alive.
    pub(super) fn tires(&mut self, i: usize) {
        let c = self.config;
        if !(c.handling || c.arms_tire || c.legs_tire) || i == self.me && (self.air.is_some() || self.drives.is_some()) {
            return;
        }
        let now = self.step;
        let up = { let f = &self.fighters[i]; f.armed && f.reload_left == 0 && !f.swims && self.holds_it_up(i).unwrap_or_else(|| f.takes_aim(now) || c.inertia && f.mind.waits_up) };
        let rests = if !up { false } else if (now + i as u64) % 6 == 0 || self.fighters[i].arms.up_for == 0 { self.has_a_rest(&self.fighters[i]) } else { self.fighters[i].arms.rests };
        let goes = self.goes(i).is_some();
        let aiming = self.aiming;
        let f = &mut self.fighters[i];
        let (stance, scope, gun, leaps, sways) = (f.stance, f.scope, f.gun as usize, f.vault.is_some(), f.does().sways);
        let a = &mut f.arms;
        let part = |s: f32| STEP_S / s;
        if i == self.me {
            a.sights = aiming;
        }
        let ran = std::mem::take(&mut a.ran);
        a.puffs = (a.puffs + if ran { part(6.0) } else { -part(8.0) }).clamp(0.0, 1.0);
        if c.legs_tire {
            a.legs = (a.legs + if ran { -part(LEGS_S) } else if leaps { 0.0 } else if goes { part(LEGS_BACK_GOING_S) } else { part(LEGS_BACK_S) }).clamp(0.0, 1.0);
            a.spent = a.legs <= 0.0 || a.spent && a.legs < LEGS_AGAIN;
        }
        (a.up_for, a.rests) = (if up { a.up_for + 1 } else { 0 }, rests);
        // Who fires from the hip has it where it points as well, after as long.
        let points = up || a.last > 0 && now - a.last < 12;
        a.brought = (a.brought + if points { STEP_S / BRINGS_S * a.quick() } else { -STEP_S / SINKS_S }).clamp(0.0, 1.0);
        if c.arms_tire {
            let costs = ARMS_STANCE[stance].min(if rests { ARMS_RESTING } else { 1.0 }) * if a.sights { ARMS_SIGHTS } else { 1.0 } * if goes { ARMS_WALKING } else { 1.0 };
            a.arms = (a.arms + if up { -part(ARMS_S) * costs } else { part(ARMS_BACK_S) }).clamp(0.0, 1.0);
        }
        if !c.handling {
            return;
        }
        let held = std::mem::take(&mut a.holds) && up && !a.gasps;
        a.breath = (a.breath + if held { -part(BREATH_S) } else { part(BREATH_BACK_S) }).clamp(0.0, 1.0);
        a.gasps = a.breath <= 0.0 || a.gasps && a.breath < BREATH_AGAIN;
        let much = sways * SWAYS[stance].min(if rests { SWAYS[2] } else { 1.0 }) * if goes { SWAYS_WALKING } else { 1.0 } * if scope && a.sights { SWAYS_SCOPED } else { 1.0 }
            * (1.0 + (SWAYS_PUFFED - 1.0) * a.puffs) * (1.0 + (SWAYS_TIRED - 1.0) * a.tired()) * if held { SWAYS_HELD } else if a.gasps { SWAYS_GASPING } else { 1.0 };
        let to = if up { SWAY * much } else { 0.0 };
        a.wide += (to - a.wide) * 0.2;
        let (was, by) = (a.drift, wander(now, i));
        a.drift = by.map(|v| v * a.wide);
        let mut moves = [a.drift[0] - was[0], a.drift[1] - was[1]];
        a.hangs = a.hangs.map(|v| v * BOTS_HAND);
        // The burst is over: a part of the way comes back.
        if a.last > 0 && now - a.last > real::GUNS[gun].every.ceil() as u64 {
            let back = a.owed.map(|v| v * (KICKS[gun % KICKS.len()].settles * STEP_S).min(1.0));
            a.owed = [a.owed[0] - back[0], a.owed[1] - back[1]];
            moves = [moves[0] - back[0], moves[1] - back[1]];
        }
        if i == self.me {
            (f.yaw, f.pitch) = (f.yaw + moves[0], (f.pitch + moves[1]).clamp(-1.3, 1.3));
        }
    }

    /// The thin bars under the health bar: left the arms, right the legs. Left, top, width, height and paint, what is empty first.
    pub(super) fn strength_bars(&self) -> Vec<([usize; 4], [f32; 3])> {
        let (me, (x, y, w, h)) = (self.player(), super::view::OFFICIAL_BAR);
        let (half, top) = (w / 2 - 4, y + h + 4);
        let bar = |on: bool, from: usize, part: f32, c: [f32; 3]| on.then(|| [([from, top, half, 3], [40.0; 3]), ([from, top, (half as f32 * part).round() as usize, 3], c)]);
        [bar(self.config.arms_tire, x, me.arms.arms, ARMS_INK), bar(self.config.legs_tire, x + w - half, me.arms.legs, LEGS_INK)].into_iter().flatten().flatten().collect()
    }
}

const ARMS_INK: [f32; 3] = [196.0, 150.0, 84.0];
const LEGS_INK: [f32; 3] = [104.0, 164.0, 120.0];

// ---- The player's own side of it. From here on nothing is known but pictures, signs, sounds and what it did itself. ----

/// It takes a rifle it knows nothing of to climb so much a round, and so many rounds to go in one act.
const TAKES_IT_TO_CLIMB: f32 = 0.0045;
const TAKES_IT_TO_FIRE: f32 = 3.5;
/// Steps the trigger is held in one act.
const BURST: u32 = 9;
/// Somebody so far away is small. Whom it does not hear stands where his chest is so much lower than the eye, on level ground: behind the shoulder the
/// camera is 0.4 m higher.
const SMALL_M: f32 = 35.0;
const CHEST_UNDER: [f32; 2] = [0.45, 0.85];
/// It keeps so much of its legs for the last stretch and for a fight, and sprints again when so much is there.
const KEEPS: f32 = 0.45;
const SPARE: f32 = 0.7;

/// The last burst: what it saw before it, and how far it drew the rifle down in it.
#[derive(Clone, Debug)]
struct Fired {
    light: Vec<u8>,
    pitch: f32,
    him: Option<Sight>,
    heading: Option<f32>,
    mag: u32,
    drawn: f32,
    of: f32,
    single: bool,
    third: bool,
}

/// What the player has learned of its own rifle, arms and legs.
#[derive(Clone, Debug)]
pub struct Own {
    /// The rules of this match have it.
    handling: bool,
    legs_tire: bool,
    /// Radians a round, standing, by what the last bursts of this rifle did, and rounds an act.
    pub climbs: f32,
    fires: f32,
    /// Which of its two guns that is, and the same two numbers of the other.
    slot: usize,
    other: (f32, f32),
    fired: Option<Fired>,
    /// What the act being chosen draws down, and what crouching or lying takes off the climb.
    draws: Option<(f32, f32)>,
    pub legs: f32,
    spent: bool,
    saves: bool,
    /// Steps of the last act that ran, and when that act was chosen.
    ran: u32,
    at: u64,
    away: f32,
    /// What its arms have left, 0 to 1, and how far its rifle is up.
    pub arms: f32,
    pub brought: f32,
    /// How often it held its breath, for the log.
    pub held: u32,
}

impl Default for Own {
    fn default() -> Self {
        Own { handling: false, legs_tire: false, climbs: TAKES_IT_TO_CLIMB, fires: TAKES_IT_TO_FIRE, slot: 0, other: (TAKES_IT_TO_CLIMB, TAKES_IT_TO_FIRE), fired: None, draws: None, legs: 1.0, spent: false, saves: false, ran: 0, at: 0, away: 0.0, arms: 1.0, brought: 0.0, held: 0 }
    }
}

/// How light every point of a picture is.
fn light(frame: &GameFrame) -> Vec<u8> {
    frame.rgb.chunks_exact(3).map(|p| ((u32::from(p[0]) * 2 + u32::from(p[1]) * 5 + u32::from(p[2])) / 8) as u8).collect()
}

/// How far the head has gone up between two pictures beyond `up` and beside a turn of `turned`, by how the ground and what stands on it have moved.
/// None where there is nothing to hold on to. As our own island is drawn a look up moves every column by as much.
fn went_up(before: &[u8], after: &[u8], turned: f32, pitch: f32, up: f32, focal: f32) -> Option<f32> {
    let (w, h) = (FRAME_W as i32, FRAME_H as i32);
    // Not its own back in the lower middle, nor the signs along the edges.
    let own = |x: i32, y: i32| (360..680).contains(&x) && y > 210;
    let meant = focal * ((pitch + up).tan() - pitch.tan());
    let mut points = Vec::new();
    for x in (40..w - 40).step_by(14) {
        let a = (x as f32 - w as f32 / 2.0) / focal;
        let b = (a.atan() + turned).tan();
        let to = w as f32 / 2.0 + focal * b;
        if b.abs() > 1.5 || !(24.0..w as f32 - 24.0).contains(&to) {
            continue;
        }
        let far = ((1.0 + b * b) / (1.0 + a * a)).sqrt();
        for y in (64..400).step_by(7).filter(|y| !own(x, *y)) {
            // From the horizon of the one picture to that of the other.
            let level = h as f32 / 2.0 + focal * (pitch + up).tan();
            let from = h as f32 / 2.0 + focal * pitch.tan() + (y as f32 - level) * far;
            points.push((x, y, to.round() as i32, from.round() as i32));
        }
    }
    let at = |p: &[u8], x: i32, y: i32| i32::from(p[(y * w + x) as usize]);
    let off = |dx: i32, dy: i32| {
        let (mut sum, mut n) = (0i64, 0i64);
        for (x, y, bx, by) in &points {
            let (bx, by) = (bx + dx, by + dy);
            if (0..w).contains(&bx) && (56..408).contains(&by) && !own(bx, by) {
                (sum, n) = (sum + i64::from((at(after, *x, *y) - at(before, bx, by)).abs()), n + 1);
            }
        }
        (n >= 250).then(|| sum as f32 / n as f32)
    };
    let mut all: Vec<(f32, i32)> = (-60..=60).filter_map(|dy| (-3..=3).filter_map(|k| off(k * 3, -dy)).min_by(f32::total_cmp).map(|v| (v, dy))).collect();
    if all.len() < 60 {
        return None;
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (best, usual) = (all[0], all[all.len() / 2].0);
    // A look that is as wrong everywhere says nothing.
    let other = all.iter().find(|a| (a.1 - best.1).abs() > 5).map_or(f32::INFINITY, |a| a.0);
    if usual < 3.0 || best.0 > usual * 0.72 || best.0 > other * 0.9 {
        return None;
    }
    let rises = meant + best.1 as f32;
    Some((pitch.tan() + rises / focal).atan() - pitch - up)
}

/// Whom it would shoot at.
fn nearest(look: &Look) -> Option<Sight> {
    look.sights.iter().filter(|s| s.kind == SightKind::Person).min_by(|a, b| a.right.abs().total_cmp(&b.right.abs())).copied()
}

impl Own {
    pub fn of(config: &super::BattleConfig) -> Self {
        Own { handling: config.handling, legs_tire: config.legs_tire, ..Own::default() }
    }

    /// Its rifle is one of those that differ: it is drawn down by what was seen of it, not by a fixed count.
    pub fn knows(&self) -> bool {
        self.handling
    }

    /// Before it decides: what did the last burst do to where it looks? Says how much higher it looks than it meant to.
    pub fn looks_again(&mut self, frame: &GameFrame, signs: &Signs, look: &Look, turned: f32, pitch: f32, third: bool, focal: f32) -> f32 {
        let Some(was) = self.fired.take() else { return 0.0 };
        let Some(rounds) = signs.mag.map(|m| was.mag.saturating_sub(m)).filter(|n| (1..=12).contains(n) && !signs.map_open) else { return 0.0 };
        if !was.single && signs.mag != Some(0) {
            self.fires += 0.5 * (rounds as f32 - self.fires);
        }
        let blank = |l: &[u8]| l[200 * FRAME_W as usize..].iter().step_by(997).all(|v| *v == l[200 * FRAME_W as usize]);
        let seen = (was.third == third).then(|| light(frame)).filter(|now| !blank(now) && !blank(&was.light)).and_then(|now| went_up(&was.light, &now, turned, was.pitch, pitch - was.pitch, focal));
        // Else by him it shot at: where he stood in the world he still stands, or near by.
        let by_him = || {
            let him = was.him.filter(|_| was.third == third)?;
            let stands = |s: &&Sight| (was.heading.zip(signs.heading).map_or(turned, |(a, b)| turn_between(a, b)) + s.right - him.right).abs() < 0.12;
            let now = look.sights.iter().filter(|s| s.kind == SightKind::Person).filter(stands).min_by(|a, b| a.right.abs().total_cmp(&b.right.abs()))?;
            Some(was.pitch + him.up - now.up - pitch).filter(|off| off.abs() < 0.09)
        };
        let (off, trust) = match seen { Some(off) => (off, 0.7), None => match by_him() { Some(off) => (off, 0.5), None => return 0.0 } };
        let each = ((was.drawn + off) / rounds as f32 / was.of).clamp(0.0, 0.03);
        self.climbs += trust * (each - self.climbs);
        off
    }

    /// Somebody who looks small: by the ear, or by how near to the horizon he stands.
    pub fn is_small(&self, metres: Option<f32>) -> bool {
        metres.unwrap_or(self.away) > SMALL_M
    }

    /// How far the nearest to the middle stands, by how low he is in the picture.
    /// How far off the nearest to the middle of the picture was at the last look, by where he stands in it.
    pub fn away(&self) -> f32 {
        self.away
    }

    /// Every gun climbs its own way: what was learned of the one goes with it when the other comes into the hands.
    pub fn takes(&mut self, slot: usize) {
        if slot != self.slot {
            let now = std::mem::replace(&mut self.other, (self.climbs, self.fires));
            (self.climbs, self.fires, self.slot, self.fired) = (now.0, now.1, slot, None);
        }
    }

    pub fn stands_off(&mut self, look: &Look, pitch: f32, third: bool) {
        let low = nearest(look).map_or(0.0, |him| -(pitch + him.up).tan());
        self.away = if low > 1e-3 { CHEST_UNDER[usize::from(third)] / low } else { f32::INFINITY };
    }

    /// The burst that follows a turn to somebody. `low`: what crouching or lying takes off the climb.
    pub fn burst(&mut self, single: bool, small: bool, low: f32) -> Vec<StepInput> {
        let keys: Vec<String> = if small { vec!["LeftShift".into()] } else { Vec::new() };
        self.held += u32::from(small);
        let aims = |steps: u32, dy: i32, fires: bool| StepInput { keys: keys.clone(), buttons: if fires { vec!["0".into(), "1".into()] } else { vec!["1".into()] }, dy, repeat: Repeat(steps), ..Default::default() };
        let rounds = if single { 3.0 } else { self.fires };
        // At the shoulder the mouse is half as fast.
        let counts = (self.climbs * low * rounds / (RAD_PER_COUNT * 0.5)).round() as i32;
        self.draws = Some((counts as f32 * RAD_PER_COUNT * 0.5, low));
        let part = |k: i32, n: i32| counts * (k + 1) / n - counts * k / n;
        let mut act = Vec::new();
        if small {
            act.push(aims(2, 0, false));
        }
        if single {
            for k in 0..3 {
                act.push(aims(1, 0, true));
                act.push(aims(1, part(k, 3), false));
                act.push(aims(4, 0, false));
            }
        } else {
            act.extend((0..BURST as i32).map(|k| aims(1, part(k, BURST as i32), true)));
        }
        act.push(StepInput::wait(1));
        act
    }

    /// After it has decided: what it needs to know at the next look.
    #[allow(clippy::too_many_arguments)]
    pub fn remembers(&mut self, frame: &GameFrame, signs: &Signs, look: &Look, act: &[StepInput], pitch_before: f32, third: bool) {
        let Some((drawn, of)) = self.draws.take().filter(|_| act.iter().any(|s| s.presses("0"))) else { return };
        let him = nearest(look);
        self.fired = signs.mag.map(|mag| Fired { light: light(frame), pitch: pitch_before, him, heading: signs.heading, mag, drawn, of, single: signs.single, third });
    }

    /// Its legs, by what it did since the last look.
    pub fn rests(&mut self, now: u64) {
        let gone = now.saturating_sub(self.at) as u32;
        for k in 0..gone {
            self.legs = (self.legs + if k < self.ran && !self.spent { -STEP_S / LEGS_S } else { STEP_S / LEGS_BACK_GOING_S }).clamp(0.0, 1.0);
            self.spent = self.legs <= 0.0 || self.spent && self.legs < LEGS_AGAIN;
        }
        (self.ran, self.at) = (0, now);
    }

    /// Steps to wait with the rifle on the way up before the first round is worth anything, after so many steps of an act.
    pub fn comes_up_in(&self, after: u32) -> u32 {
        ((0.75 - self.brought) * BRINGS_S / STEP_S - after as f32).ceil().max(0.0) as u32
    }

    /// What its acts take from its arms, as the rules have it: nobody tells it more than the bar on its screen does.
    pub fn counts_its_arms(&mut self, act: &[StepInput], low: bool) {
        for s in act {
            let goes = ["w", "a", "s", "d"].iter().any(|k| s.has(k));
            let costs = ARMS_STANCE[usize::from(low)] * if goes { ARMS_WALKING } else { 1.0 };
            self.brought = (self.brought + s.repeat.0 as f32 * if s.buttons.is_empty() { -STEP_S / SINKS_S } else { STEP_S / BRINGS_S }).clamp(0.0, 1.0);
            self.arms = (self.arms + s.repeat.0 as f32 * if s.presses("1") { -STEP_S / ARMS_S * costs } else { STEP_S / ARMS_BACK_S }).clamp(0.0, 1.0);
        }
    }

    /// How many steps from now on the key for a run makes it run.
    pub fn can_run(&self) -> u32 {
        if !self.legs_tire { u32::MAX } else if self.spent { 0 } else { (self.legs * LEGS_S * STEPS_PER_S as f32) as u32 }
    }

    /// Runs become a steady pace when the legs are to be kept: not when it is late, hurt, in a fight, or gets away from something. The way is as long as
    /// before and takes longer. Says what part of the metres it was meant to come is left.
    pub fn paces(&mut self, act: &mut [StepInput], needs: bool, longest: u32) -> f32 {
        if !self.legs_tire {
            return 1.0;
        }
        self.saves = !needs && (self.legs < KEEPS || self.saves && self.legs < SPARE);
        let (mut meant, mut comes) = (0.0, 0.0);
        for s in act.iter_mut().filter(|s| s.has("w") && s.has("LeftShift") && !s.presses("1")) {
            meant += s.repeat.0 as f32 * real::SPRINT_ARMED;
            if self.saves {
                s.keys.retain(|k| k != "LeftShift");
                // A step that turns the eyes turns them as far as it was told and no farther.
                if s.dx == 0 && s.dy == 0 {
                    s.repeat = Repeat(((s.repeat.0 as f32 * real::SPRINT_ARMED / real::SPEED[0]).round() as u32).min(longest.max(s.repeat.0)));
                }
                comes += s.repeat.0 as f32 * real::SPEED[0];
            } else {
                // Out of strength the key does nothing, and it goes on steadily.
                let can = if self.spent { 0 } else { ((self.legs * LEGS_S * STEPS_PER_S as f32) as u32).min(s.repeat.0) };
                self.ran += s.repeat.0;
                comes += can as f32 * real::SPRINT_ARMED + (s.repeat.0 - can) as f32 * real::SPEED[0];
            }
        }
        if meant > 0.0 { comes / meant } else { 1.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::super::player::read_signs;
    use super::super::video::streamed;
    use super::super::{BattleConfig, Level};
    use super::*;

    /// The player and one other on a bare plain, by the rules of the closer look.
    fn plain(config: BattleConfig) -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, like: false, ..config });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.loot.clear();
        b.stand(0, (200.0, 60.0), 0);
        b.stand(1, (200.0, 390.0), 0);
        b.fighters[1].alive = false;
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare, me.yaw, me.pitch) = (true, 30, 90, 0.0, 0.0);
        me.stays_put();
        b
    }

    fn close() -> BattleConfig {
        BattleConfig { handling: true, arms_tire: true, legs_tire: true, ..BattleConfig::official_close() }
    }

    fn holds(buttons: &[&str], keys: &[&str], steps: u32) -> StepInput {
        StepInput { buttons: buttons.iter().map(|b| b.to_string()).collect(), ..StepInput::hold(keys, steps) }
    }

    /// Where a burst of so many rounds leads the rifle, round by round, without the drift.
    fn climbs(gun: u8, stance: usize, rounds: u32) -> Vec<[f32; 2]> {
        let mut b = plain(BattleConfig { arms_tire: false, ..close() });
        (b.fighters[0].gun, b.fighters[0].stance) = (gun, stance);
        (0..rounds).map(|k| {
            b.step += real::GUNS[gun as usize].every.round() as u64 + u64::from(k == 0);
            b.kicks(0);
            [b.fighters[0].yaw, b.fighters[0].pitch]
        }).collect()
    }

    #[test]
    fn every_gun_climbs_and_wanders_its_own_way_and_no_two_bursts_are_quite_alike() {
        let up = |gun: u8, stance: usize| climbs(gun, stance, 10)[9][1];
        assert!(up(1, 0) > up(0, 0) * 1.25 && up(2, 0) < up(0, 0) * 0.6 && up(3, 0) > up(1, 0) * 1.6, "{} {} {} {}", up(0, 0), up(1, 0), up(2, 0), up(3, 0));
        for (gun, kick) in KICKS.iter().enumerate() {
            for stance in [1, 2] {
                assert!((up(gun as u8, stance) / up(gun as u8, 0) - kick.stance[stance]).abs() < 0.02);
            }
        }
        // The first round jumps; sideways it wanders, and not the same for two guns.
        let m416 = climbs(0, 0, 10);
        assert!(m416[0][1] > (m416[2][1] - m416[1][1]) * 1.2);
        assert!(m416.iter().any(|p| p[0].abs() > 0.001) && (0..10).any(|k| (m416[k][0] - climbs(2, 0, 10)[k][0]).abs() > 0.001));
        // Two bursts of one gun go much the same way, and not the very same.
        let mut b = plain(close());
        let mut burst = || {
            (b.step, b.fighters[0].yaw, b.fighters[0].pitch) = (b.step + 60, 0.0, 0.0);
            for _ in 0..8 { b.step += 3; b.kicks(0); }
            [b.fighters[0].yaw, b.fighters[0].pitch]
        };
        let (one, two) = (burst(), burst());
        assert!(one != two && (one[1] / two[1] - 1.0).abs() < 0.15 && (one[0] - two[0]).abs() < 0.008, "{one:?} {two:?}");
    }

    #[test]
    fn a_part_of_the_climb_comes_back_and_not_what_was_drawn_down() {
        let after = |dy: i32| {
            let mut b = plain(BattleConfig { arms_tire: false, ..close() });
            b.act_unseen(&[StepInput { dy, ..holds(&["0"], &[], 9) }]).unwrap();
            let high = b.player().pitch;
            b.act_unseen(&[StepInput::wait(45)]).unwrap();
            (high, b.player().pitch)
        };
        let (high, then) = after(0);
        assert!(high > 0.015 && (then / high - 0.5).abs() < 0.12, "{high} {then}");
        // Held level by the mouse it does not sink below that.
        let (level, then) = after(3);
        assert!((level - then).abs() < 0.0025, "{level} {then}");
    }

    /// How far the aim gets from its middle in ten seconds with the rifle up.
    fn drifts(config: BattleConfig, buttons: &[&str], keys: &[&str], set: impl Fn(&mut Battle), steps: u32) -> f32 {
        let mut b = plain(config);
        set(&mut b);
        let mut far = 0.0f32;
        for _ in 0..steps {
            b.act_unseen(&[holds(buttons, keys, 1)]).unwrap();
            far = far.max(b.fighters[0].arms.drift[0].hypot(b.fighters[0].arms.drift[1]));
            assert!((b.player().yaw - b.fighters[0].arms.drift[0]).abs() < 1e-4, "the view goes with it");
        }
        far
    }

    #[test]
    fn the_aim_drifts_and_least_of_him_who_lies() {
        let fresh = BattleConfig { arms_tire: false, legs_tire: false, ..close() };
        let of = |stance: usize| drifts(fresh, &["1"], &[], |b| b.fighters[0].stance = stance, 300);
        let (stands, crouches, lies) = (of(0), of(1), of(2));
        assert!((crouches / stands - 0.5).abs() < 0.05 && (lies / stands - 0.2).abs() < 0.05, "{stands} {crouches} {lies}");
        assert_eq!(drifts(fresh, &[], &[], |_| (), 100), 0.0, "with the rifle down nothing drifts");
        assert_eq!(drifts(BattleConfig { handling: false, ..fresh }, &["1"], &[], |_| (), 100), 0.0);
        let panting = drifts(fresh, &["1"], &[], |b| b.fighters[0].arms.puffs = 1.0, 90);
        assert!(panting > 1.3 * drifts(fresh, &["1"], &[], |_| (), 90), "after a run");
        let scoped = drifts(fresh, &["1"], &[], |b| { b.sights_up(); b.fighters[0].scope = true }, 300);
        assert!(scoped > 1.3 * stands, "{scoped}");
    }

    #[test]
    fn a_held_breath_stills_the_aim_until_it_runs_out() {
        let fresh = BattleConfig { arms_tire: false, legs_tire: false, ..close() };
        let mut b = plain(fresh);
        let mut wide = Vec::new();
        for _ in 0..30 * 9 {
            b.act_unseen(&[holds(&["1"], &["LeftShift"], 1)]).unwrap();
            wide.push(b.fighters[0].arms.wide);
        }
        let most = |r: std::ops::Range<usize>| wide[r].iter().copied().fold(0.0, f32::max);
        assert!(most(0..170) < SWAY * 0.15, "held");
        assert!(most(190..269) > SWAY * 1.8, "and worse than before when it is gone");
        assert!(b.fighters[0].arms.breath > 0.2, "it comes back though the key is still down");
        // Without the rifle up the key only runs, and costs no breath.
        let mut b = plain(fresh);
        b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 60)]).unwrap();
        assert_eq!(b.fighters[0].arms.breath, 1.0);
        assert!(b.player().z > 60.0 + 11.0);
    }

    #[test]
    fn arms_tire_with_the_rifle_up_and_rest_with_it_down() {
        let left = |config: BattleConfig, stance: usize, buttons: &[&str], keys: &[&str], sights: bool| {
            let mut b = plain(config);
            b.fighters[0].stance = stance;
            if sights { b.sights_up(); }
            b.act_unseen(&[holds(buttons, keys, 240)]).unwrap();
            b.fighters[0].arms.arms
        };
        let stands = left(close(), 0, &["1"], &[], false);
        assert!((stands - (1.0 - 8.0 / ARMS_S)).abs() < 0.02, "{stands}");
        assert!(left(close(), 0, &[], &[], true) < stands && left(close(), 0, &["1"], &["s"], false) < stands - 0.1, "sights and steps cost more");
        assert!(left(close(), 1, &["1"], &[], false) > stands + 0.1 && left(close(), 2, &["1"], &[], false) > 0.94);
        assert_eq!(left(close(), 0, &[], &[], false), 1.0);
        assert_eq!(left(BattleConfig { arms_tire: false, ..close() }, 0, &["1"], &[], false), 1.0, "switched off");
        let mut b = plain(close());
        b.fighters[0].arms.arms = 0.0;
        // At the end of it he still shoots: later up, and from the hip until then.
        b.act_unseen(&[holds(&["1"], &[], 1)]).unwrap();
        assert!(!b.fighters[0].arms.is_up() && b.fighters[0].arms.quick() < 0.6);
        b.act_unseen(&[holds(&["0", "1"], &[], 12)]).unwrap();
        assert!(b.fighters[0].arms.is_up() && b.truth().shots > 2);
        assert!(b.fighters[0].arms.wide > SWAY * 1.8);
        b.act_unseen(&[StepInput::wait(180)]).unwrap();
        assert!((b.fighters[0].arms.arms - 0.5).abs() < 0.05);
    }

    #[test]
    fn a_rifle_on_a_sill_costs_next_to_nothing() {
        let mut b = Battle::new(7, BattleConfig { bots: 1, size_m: 800.0, like: false, ..close() });
        b.fighters[1].alive = false;
        b.goes_on = true;
        let windows: Vec<_> = b.houses.iter().flat_map(|h| h.openings.iter()).filter(|o| o.window && o.pane.is_some() && o.storey == 0).copied().take(20).collect();
        let (mut before, mut turned) = (0, 0);
        for o in &windows {
            let me = &mut b.fighters[0];
            (me.x, me.y, me.z, me.yaw, me.armed, me.mag) = (o.at[0] - o.out.sin() * 0.6, o.at[1] - 1.6, o.at[2] - o.out.cos() * 0.6, o.out, true, 30);
            before += u32::from(b.has_a_rest(&b.fighters[0]));
            b.fighters[0].yaw += std::f32::consts::PI;
            turned += u32::from(b.has_a_rest(&b.fighters[0]));
        }
        assert!(windows.len() > 8 && before as usize * 10 >= windows.len() * 7 && turned <= 2, "{before} rest before {} windows, {turned} with the room before them", windows.len());
    }

    #[test]
    fn a_sprint_ends_and_comes_back_after_about_as_long_and_a_steady_run_never() {
        let mut b = plain(close());
        let mut speeds = Vec::new();
        for _ in 0..40 {
            let was = b.player().z;
            b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 30)]).unwrap();
            speeds.push(b.player().z - was);
        }
        let full = speeds.iter().take_while(|v| **v > 5.9).count();
        assert!((12..=20).contains(&full), "{speeds:?}");
        assert!(speeds.iter().all(|v| *v > 4.65), "with the key down never slower than a steady run: {speeds:?}");
        assert!(speeds.iter().sum::<f32>() > 40.0 * 4.8);
        b.fighters[0].arms.legs = 0.0;
        b.fighters[0].arms.spent = true;
        b.act_unseen(&[StepInput::wait(300)]).unwrap();
        b.act_unseen(&[StepInput::wait(120)]).unwrap();
        assert!(b.fighters[0].arms.legs > 0.98);
        let mut b = plain(BattleConfig { legs_tire: false, ..close() });
        for _ in 0..2 {
            b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 300)]).unwrap();
        }
        assert!((b.player().z - 60.0 - 20.0 * real::SPRINT_ARMED).abs() < 1.0, "switched off");
        let mut b = plain(close());
        b.leapt(0);
        assert!((b.fighters[0].arms.legs - 1.0 + LEGS_LEAP).abs() < 1e-6);
    }

    #[test]
    fn bots_obey_the_same() {
        let mut b = plain(close());
        (b.fighters[1].alive, b.fighters[1].armed, b.fighters[1].mag) = (true, true, 30);
        // Its rounds stray by stance and pace, from the sights when he is far.
        b.fighters[1].arms.up_for = 60;
        let (far, near) = (b.strays_of(1, 60.0), b.strays_of(1, 15.0));
        assert_eq!((far, near), (super::super::world::STRAYS[2], super::super::world::STRAYS[1]));
        assert!(b.fighters[1].arms.holds == false, "close by nobody holds his breath");
        b.fighters[1].stance = 1;
        assert_eq!(b.strays_of(1, 15.0), near * 0.5);
        (b.fighters[1].arms.up_for, b.fighters[1].arms.arms) = (0, 0.0);
        assert_eq!(b.strays_of(1, 15.0), super::super::world::STRAYS[0] * 0.5, "tired arms have it up later");
        // Its rifle climbs as the player's does.
        b.fighters[1].stance = 0;
        b.kicks(1);
        assert!(b.points_beside(1)[1] > 0.004 && b.points_beside(0) == [0.0; 2]);
        // And it runs no longer than he can.
        let mut gone = Vec::new();
        for _ in 0..30 * 30 {
            let was = b.fighters[1].x;
            b.walk(1, -std::f32::consts::FRAC_PI_2, 6.2);
            b.tires(1);
            gone.push(was - b.fighters[1].x);
        }
        assert!(gone[..30 * 12].iter().all(|v| *v > 0.2) && gone[30 * 17..30 * 18].iter().all(|v| *v < 0.16), "{:?}", gone.iter().step_by(30).collect::<Vec<_>>());
    }

    #[test]
    fn nothing_of_it_reaches_the_other_rules() {
        for config in [BattleConfig::default(), BattleConfig::official_like(), BattleConfig { official_screen: true, ..BattleConfig::official_like() }, BattleConfig { close: true, green: true, ..BattleConfig::official_like() }] {
            assert!(!config.handling && !config.arms_tire && !config.legs_tire);
            let mut b = plain(config);
            let before = format!("{:?}", b.fighters[0].arms);
            assert!(b.strength_bars().is_empty());
            b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 200), holds(&["0", "1"], &["LeftShift"], 60)]).unwrap();
            b.tires(0);
            assert_eq!(format!("{:?}", b.fighters[0].arms), before);
        }
        let own = Own::of(&BattleConfig::official_like());
        assert!(!own.knows() && !own.legs_tire);
    }

    #[test]
    fn the_bars_hide_no_sign_clean_or_through_a_stream() {
        for (k, health) in [100.0f32, 71.0, 30.0, 8.0].into_iter().enumerate() {
            let mut with = Battle::new(3, BattleConfig { bots: 1, ..close() });
            with.set_down(2040.0 + k as f32 * 90.0, 2040.0, k as f32);
            let me = &mut with.fighters[0];
            (me.health, me.armed, me.mag, me.spare, me.medkits, me.grenades) = (health, true, 17, 45, 2, 1);
            (me.arms.arms, me.arms.legs) = ([1.0, 0.4, 0.0, 0.7][k], [0.1, 1.0, 0.6, 0.0][k]);
            let mut without = with.clone();
            (without.config.arms_tire, without.config.legs_tire) = (false, false);
            for open in [false, true] {
                (with.map_open, without.map_open) = (open, open);
                let (a, b) = (with.clear_frame(), without.clear_frame());
                assert_ne!(a.rgb, b.rgb, "there are bars");
                assert_eq!(read_signs(&a), read_signs(&b));
                assert_eq!(read_signs(&streamed(&a, 10.0)), read_signs(&streamed(&b, 10.0)), "health {health}, map {open}");
            }
        }
    }

    #[test]
    fn the_player_learns_a_rifle_it_never_held_from_the_picture() {
        use super::super::gun_drills::{range, Case};
        for (gun, kick) in KICKS.iter().enumerate() {
            let end = range(77, BattleConfig { arms_tire: false, ..close() }, Case { gun: gun as u8, stance: 0, far: 40.0, parts: Default::default() }, 4).unwrap();
            println!("{gun}: {end:?}, it climbs {}", kick.climbs);
            assert!((end.believes / kick.climbs - 1.0).abs() < 0.45, "gun {gun} climbs {} and is believed to climb {}", kick.climbs, end.believes);
        }
    }

    #[test]
    fn a_picture_says_how_far_the_rifle_climbed() {
        let mut b = Battle::new(3, BattleConfig { bots: 1, ..close() });
        let (mut said, mut wrong) = (0, 0);
        for k in 0..12 {
            b.set_down(900.0 + k as f32 * 190.0, 1700.0 + k as f32 * 60.0, k as f32 * 0.9);
            let before = light(&b.clear_frame());
            let (turned, up, climbs) = (0.03 * (k % 5) as f32 - 0.06, -0.01, 0.004 * (k % 6) as f32);
            (b.fighters[0].yaw, b.fighters[0].pitch) = (b.fighters[0].yaw + turned, up + climbs);
            if let Some(off) = went_up(&before, &light(&b.clear_frame()), turned, 0.0, up, b.focal()) {
                said += 1;
                wrong += u32::from((off - climbs).abs() > 0.002);
            }
        }
        assert!(said >= 8 && wrong <= 3, "{said} of 12 said, {wrong} wrong");
    }

    #[test]
    fn it_holds_its_breath_for_who_is_far_and_lets_the_rifle_down_when_nobody_is_there() {
        let shoots = |up: f32| {
            let mut player = super::super::survivor::Survivor::of(&close());
            let signs = Signs { heading: Some(1.0), health: 100.0, health_read: true, mag: Some(30), spare: 30, ..Signs::default() };
            let blank = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
            let there = Look { sights: vec![Sight { kind: SightKind::Person, right: 0.05, up }], ways: vec![9.0; super::super::senses::WAYS], ..Look::default() };
            let at = player.decide(&blank, &signs, &there);
            let nobody = player.decide(&blank, &signs, &Look { sights: Vec::new(), ways: vec![9.0; super::super::senses::WAYS], ..Look::default() });
            super::super::check_act(&at).unwrap();
            assert!(at.iter().any(|s| s.presses("0")) && !at.last().unwrap().presses("1") && nobody.iter().all(|s| !s.presses("1")));
            at.iter().filter(|s| s.presses("0")).all(|s| s.has("LeftShift"))
        };
        assert!(shoots(-0.014) && !shoots(-0.09));
    }

    #[test]
    fn a_look_aside_on_a_run_goes_as_far_when_the_legs_are_kept() {
        let mut own = Own::of(&close());
        own.legs = 0.2;
        let mut act = vec![StepInput::hold(&["w", "LeftShift"], 20), StepInput { dx: 40, ..StepInput::hold(&["w", "LeftShift", "LeftAlt"], 4) }];
        own.paces(&mut act, false, 52);
        assert!(act[0].repeat.0 > 20 && act[1].repeat.0 == 4 && act.iter().all(|s| !s.has("LeftShift")), "{act:?}");
    }

    #[test]
    fn it_keeps_its_legs_and_spends_them_when_it_has_to() {
        let mut own = Own::of(&close());
        let run = || vec![StepInput::hold(&["w", "LeftShift"], 30)];
        let mut now = 0;
        let mut go = |own: &mut Own, needs: bool, times: u32| (0..times).filter(|_| {
            own.rests(now);
            let mut act = run();
            own.paces(&mut act, needs, 52);
            now += u64::from(act[0].repeat.0);
            act[0].has("LeftShift")
        }).count();
        let sprints = go(&mut own, false, 60);
        assert!((10..50).contains(&sprints) && own.legs >= KEEPS - 0.08, "{sprints} of 60, {} left", own.legs);
        assert_eq!(go(&mut own, true, 30), 30, "late it runs all it can");
        // Its memory is what the island has.
        let mut b = plain(BattleConfig { arms_tire: false, ..close() });
        let (mut own, mut act) = (Own::of(&close()), Vec::new());
        for _ in 0..30 {
            own.rests(b.step);
            act.clear();
            act.extend(run());
            own.paces(&mut act, true, 52);
            b.act_unseen(&act).unwrap();
            own.rests(b.step);
            assert!((own.legs - b.fighters[0].arms.legs).abs() < 0.13, "{} and not {}", own.legs, b.fighters[0].arms.legs);
        }
    }

    #[test]
    fn the_island_empties_as_it_did_before_the_guns_differed() {
        use rayon::prelude::*;
        // The bounds of `as_many_are_left_as_public_numbers_let_one_expect`, by the rules of the closer look.
        let left = |level: Level, at: u32| {
            let games: Vec<u32> = (985_001..985_007u64).into_par_iter().map(|seed| Battle::left_after(seed, BattleConfig { bots_play: level, ..close() }, &[at])[0]).collect();
            games.iter().sum::<u32>() / games.len() as u32
        };
        let (calm, high) = (left(Level::Calm, 600), left(Level::High, 850));
        assert!((85..=96).contains(&calm) && (20..=45).contains(&high), "{calm} {high}");
    }

    #[test]
    fn a_duel_by_these_rules_goes_the_same_way_again() {
        let once = || format!("{:?}", super::super::gun_drills::duel(4, close(), Level::High).unwrap());
        assert_eq!(once(), once());
    }
}
