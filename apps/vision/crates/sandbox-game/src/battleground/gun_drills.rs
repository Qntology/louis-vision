//! What the handling of guns (arms.rs) does to those who shoot: a player told where people are fires at somebody who stands still, and duels against
//! bots by the rules of the closer look. With and without a rule on the same seeds.

use super::drills::{place_player, set_duel};
use super::moves::{Landing, Lands};
use super::hearing::Noise;
use super::senses::{pixel_of, turn_by, Look, Numb, Senses, Sight, SightKind};
use super::survivor::{play_on, Survivor, Told};
use super::world::{Battle, Zone};
use super::{real, BattleConfig, Level};

const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };

/// A small island by these rules on which nobody comes down from a plane.
pub(super) fn ground(seed: u64, config: BattleConfig, size_m: f32) -> Battle {
    let mut b = Battle::new(seed, BattleConfig { size_m, bots: 1, like: false, streamed: false, ..config });
    (b.config.like, b.goes_on) = (config.like, true);
    let whole = Zone { x: size_m / 2.0, z: size_m / 2.0, r: size_m * 0.6 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    b
}

/// Eyes that see one man however far he stands. Matches tell nobody beyond a hundred metres.
struct Sees(Vec<Sight>);

impl Senses for Sees {
    fn name(&self) -> &str {
        "sees him"
    }
    fn look_at_picture(&mut self, _: &crate::render::GameFrame) -> Look {
        Look { sights: self.0.clone(), ways: Vec::new(), ..Look::default() }
    }
    fn listen_to_piece(&mut self, _: &[i16]) -> Vec<Noise> {
        Vec::new()
    }
}

/// Where his chest is in the picture, in the words of eyes that were taught at the old width of view.
fn sees_him(b: &Battle) -> Sees {
    let part = super::view::focal() / b.focal();
    let of = pixel_of(b, b.fighters[1].chest()).map(|(x, y, _)| turn_by(x, y, b.player().pitch, b.focal()));
    Sees(of.map(|(right, up)| Sight { kind: SightKind::Person, right: (right.tan() / part).atan(), up: (up.tan() / part).atan() }).into_iter().collect())
}

/// One gun, one stance and one distance on a bare plain.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Case {
    pub gun: u8,
    pub stance: usize,
    pub far: f32,
    pub parts: super::kit::Parts,
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Rounds {
    pub fired: u32,
    pub hit: u32,
    /// What the player believes its rifle climbs a round, at the end.
    pub believes: f32,
}

/// `goes` times it turns to him and fires three bursts. It is never told which gun it has.
pub fn range(seed: u64, config: BattleConfig, case: Case, goes: u32) -> Result<Rounds, String> {
    let mut b = ground(seed, config, 600.0);
    b.clear_field();
    b.green = None;
    let from = (300.0, 200.0);
    let mut player = Survivor::of(&b.config);
    (player.thinks, player.lies) = (2, case.stance == 2);
    let gun = real::GUNS[case.gun as usize];
    for _ in 0..goes {
        let aside = b.dice(-0.25, 0.25);
        for burst in 0..3 {
            b.stand(0, from, case.stance);
            b.stand(1, (from.0, from.1 + case.far), 0);
            b.loot.clear();
            b.lying.clear();
            let him = &mut b.fighters[1];
            // He stands there as somebody who has just come down hard, for ever.
            (him.alive, him.fell, him.armed, him.lands) = (true, None, false, Some(Landing { how: Lands::Hard, left: 1 << 30, way: 0.0, spread: 0.0, hung: false }));
            him.stays_put();
            let me = &mut b.fighters[0];
            (me.gun, me.armed, me.spare, me.kit.parts, me.scope) = (case.gun, true, 90, case.parts, case.parts.times() > 1.0);
            if burst == 0 {
                (me.yaw, me.pitch, me.mag) = (aside, 0.0, gun.mag);
                player.pitch = 0.0;
                me.stays_put();
            } else if me.mag < 7 {
                me.mag = gun.mag;
            }
            let (frame, known) = (b.frame(), b.mixer.heard.len());
            let mut eyes = sees_him(&b);
            // The picture after the act is not looked at: he is set up anew.
            b.signs_only = true;
            player.turn_of(&mut b, &mut eyes, &frame, &[], known, Told::default(), false)?;
            b.signs_only = false;
        }
        // Between two of them it rests.
        b.fighters[0].arms = Default::default();
    }
    let t = b.truth();
    Ok(Rounds { fired: t.shots, hit: t.hits, believes: player.own.climbs })
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct DuelEnd {
    pub seed: u64,
    pub gun: u8,
    pub won: bool,
    pub lost: bool,
    pub seconds: f32,
    pub shots: u32,
    pub hits: u32,
}

/// The player, told what there is, against one bot; both with the same gun, another for every fourth seed. Where parts are known both have the same ones
/// on it, by the seed, and another gun with others on the back.
pub fn duel(seed: u64, config: BattleConfig, level: Level) -> Result<DuelEnd, String> {
    let mut b = ground(seed ^ 0x6775_6e00, BattleConfig { bots_play: level, ..config }, 800.0);
    let at = place_player(&mut b)?;
    set_duel(&mut b, seed, at)?;
    let gun = (seed / 3 % 4) as u8;
    for f in &mut b.fighters {
        (f.gun, f.mag) = (gun, real::GUNS[gun as usize].mag);
    }
    if b.config.parts {
        use super::kit::{Parts, Piece, KINDS};
        let (two, fit) = (b.config.two_guns, b.config.parts_fit);
        let mut some = |gun: u8| Parts(std::array::from_fn(|s| { let k = b.dice(-1.0 * f32::from(KINDS[s]), f32::from(KINDS[s]) + 0.99).max(0.0) as u8; if Parts::may(gun, s, k, fit) { k } else { 0 } }));
        let (hand, back) = (some(gun), Piece { gun: (gun + 1) % 4, mag: real::GUNS[(gun as usize + 1) % 4].mag, parts: some((gun + 1) % 4) });
        for f in &mut b.fighters {
            (f.kit.parts, f.scope, f.kit.other) = (hand, hand.times() > 1.0, two.then_some(back));
            // With rounds by calibre also for the one on the back.
            f.kit.rounds = [if fit { 60 } else { 0 }; 4];
        }
    }
    let mut player = Survivor::of(&b.config);
    player.thinks = 2;
    while b.step < 30 * 90 && b.fighters[1].alive && b.player().alive {
        let until = b.step + 30;
        play_on(&mut b, &mut player, &mut Numb, until, ALL, false)?;
    }
    let (t, he) = (b.truth(), b.fighters[1].alive);
    Ok(DuelEnd { seed, gun, won: !he && b.player().alive, lost: !b.player().alive, seconds: b.step as f32 / 30.0, shots: t.shots, hits: t.hits })
}

/// The two in one room without windows, six metres apart, each with a gun; the player's has a lamp on it.
pub fn room(seed: u64, config: BattleConfig, level: Level) -> Result<DuelEnd, String> {
    let mut b = ground(seed ^ 0x726f_6f6d, BattleConfig { bots_play: level, ..config }, 800.0);
    let homes: Vec<_> = b.houses.iter().filter(|h| h.openings.iter().all(|o| !o.window) && h.hi[0] - h.lo[0] > 8.4).map(|h| (h.lo, h.hi, h.floor)).collect();
    let (lo, hi, floor) = *homes.get(seed as usize % homes.len().max(1)).ok_or("no such room")?;
    let (x, z) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
    b.loot.clear();
    b.lying.clear();
    b.air = None;
    let (mine, his) = [(0.2, 3.0), (3.0, 0.2), (1.6, 1.6)][(seed % 3) as usize];
    for (i, x, yaw) in [(0, x - 3.0, std::f32::consts::FRAC_PI_2 + mine), (1, x + 3.0, -std::f32::consts::FRAC_PI_2 + his)] {
        b.stand(i, (x, z), 0);
        let f = &mut b.fighters[i];
        (f.y, f.yaw, f.pitch, f.armed, f.mag, f.spare, f.gun, f.goal) = (floor, yaw, 0.0, true, 30, 60, 0, (x, z));
        f.stays_put();
    }
    if b.config.lamps {
        b.fighters[0].kit.parts = super::kit::Parts::default().with(super::kit::RAIL, super::kit::LAMP);
    }
    let mut player = Survivor::of(&b.config);
    player.thinks = 2;
    while b.step < 30 * 60 && b.fighters[1].alive && b.player().alive {
        let until = b.step + 15;
        play_on(&mut b, &mut player, &mut Numb, until, ALL, false)?;
    }
    let (t, he) = (b.truth(), b.fighters[1].alive);
    Ok(DuelEnd { seed, gun: 0, won: !he && b.player().alive, lost: !b.player().alive, seconds: b.step as f32 / 30.0, shots: t.shots, hits: t.hits })
}

/// Seconds until it is inside a zone 300 to 700 m away that does not wait, alone and with its rifle; none within five minutes.
pub fn late(seed: u64, config: BattleConfig) -> Result<Option<f32>, String> {
    let mut b = ground(seed ^ 0x6c61_7465, config, 1000.0);
    place_player(&mut b)?;
    b.fighters[1].alive = false;
    b.loot.clear();
    let me = &mut b.fighters[0];
    (me.armed, me.mag, me.spare) = (true, 30, 90);
    let (here, land) = ((me.x, me.z), b.land.clone());
    let goal = (0..400).map(|_| (b.dice(90.0, 910.0), b.dice(90.0, 910.0))).find(|p| (370.0..770.0).contains(&(p.0 - here.0).hypot(p.1 - here.1)) && land.height(p.0, p.1) > 0.8).ok_or("no place for the zone")?;
    (b.next_zone, b.phase_left) = (Zone { x: goal.0, z: goal.1, r: 70.0 }, 30 * 20);
    let mut player = Survivor::of(&b.config);
    player.thinks = 2;
    while b.step < 30 * 300 && b.player().alive {
        let until = b.step + 15;
        play_on(&mut b, &mut player, &mut Numb, until, ALL, false)?;
        if b.next_zone.outside(b.player().x, b.player().z) == 0.0 {
            return Ok(Some(b.step as f32 / 30.0));
        }
    }
    Ok(None)
}
