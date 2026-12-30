//! How good the sense for cover is ([`super::cover_sense`]), by looks on the island whose truth is known, and what the rules built on it win.
//! The truth is asked here and in the counts, never by the player.

use super::cover_sense::{two_looks, Moved, Refused, Seen, Stood, Upright};
use super::gun_drills::ground;
use super::senses::pixel_of;
use super::world::{turn_between, Battle, Solid};
use super::{BattleConfig, Repeat, StepInput};
use crate::render::GameFrame;

/// So near a thing is asked for.
pub const ASKED_M: f32 = 25.0;

/// Something that truly stands there and stops rounds, of which most could be seen.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Stands {
    pub kind: Solid,
    /// How far to the right, how far off and how wide, from the player's own eye.
    pub right: f32,
    pub metres: f32,
    pub wide: f32,
    pub found: bool,
    /// Its own back, the map or the signs lie over the place.
    pub under_signs: bool,
}

/// One thing the sense spoke of, and what is there.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Said {
    pub thing: Upright,
    pub right: f32,
    pub metres: f32,
    pub wide: f32,
    /// What a round meets on the way to its middle, a metre over the ground, of what is low 0.7 m: how far, if anything is there within two metres of the place.
    pub meets: Option<f32>,
    /// How wide what stops rounds there truly is, across the line of sight.
    pub truly_wide: f32,
    pub bush: bool,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Measured {
    pub seed: u64,
    pub refused: Option<Refused>,
    /// Whether the step went as far as it was meant to.
    pub came: f32,
    pub meant: f32,
    pub leans: f32,
    pub truly_leans: f32,
    pub ground: f32,
    pub ms: f32,
    pub stands: Vec<Stands>,
    pub said: Vec<Said>,
}

/// The pictures of a measured pair, to be looked at.
pub struct Pictures {
    pub before: GameFrame,
    pub after: GameFrame,
    pub seen: Option<Seen>,
}

/// The eye of somebody at the player's feet, a metre over the ground there.
fn stopped(b: &Battle, right: f32, metres: f32) -> Option<f32> {
    let me = b.player();
    let way = me.yaw + right;
    let (x, z) = (me.x + way.sin() * metres, me.z + way.cos() * metres);
    let (from, to) = ([me.x, me.y + 1.0, me.z], [x, b.land.height(x, z) + 1.0, z]);
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let far = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.1);
    let t = b.first_solid(from, d.map(|v| v / far), far + 3.0);
    (t < far + 2.9).then_some(t)
}

/// The same for a round that comes to within two metres of the place, whatever stands on the way before.
fn hits_there(b: &Battle, right: f32, metres: f32, high: f32) -> Option<f32> {
    let me = b.player();
    let (way, begins) = (me.yaw + right, (metres - 2.0).max(0.0));
    let (x, z) = (me.x + way.sin() * begins, me.z + way.cos() * begins);
    let (tx, tz) = (me.x + way.sin() * (metres + 2.0), me.z + way.cos() * (metres + 2.0));
    let (from, to) = ([x, b.land.height(x, z) + high, z], [tx, b.land.height(tx, tz) + high, tz]);
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let far = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.1);
    let t = b.first_solid(from, d.map(|v| v / far), far);
    (t < far - 1e-3).then_some(begins + t)
}

/// What stands within [`ASKED_M`] of the player and in his picture.
pub fn truly_stand(b: &Battle) -> Vec<Stands> {
    let (me, cam) = (b.player().clone(), b.camera());
    let shown = |p: [f32; 3], lo: [f32; 2], hi: [f32; 2]| {
        let d = [p[0] - cam[0], p[1] - cam[1], p[2] - cam[2]];
        let far = d.iter().map(|v| v * v).sum::<f32>().sqrt();
        let d = d.map(|v| v / far);
        let t = b.first_solid(cam, d, far + 0.5);
        let at = [cam[0] + d[0] * t, cam[2] + d[2] * t];
        (0..2).all(|k| at[k] > lo[k] - 0.1 && at[k] < hi[k] + 0.1) && !b.green.as_ref().is_some_and(|g| g.hides(&b.land, cam, p))
    };
    let mut out = Vec::new();
    let mut add = |kind: Solid, lo: [f32; 2], hi: [f32; 2], top: f32| {
        let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let (far, way) = ((middle[0] - me.x).hypot(middle[1] - me.z), (middle[0] - me.x).atan2(middle[1] - me.z));
        let near = [me.x.clamp(lo[0], hi[0]), me.z.clamp(lo[1], hi[1])];
        let metres = (near[0] - me.x).hypot(near[1] - me.z);
        let ground = b.land.height(middle[0], middle[1]);
        if metres > ASKED_M || metres < 0.6 || top - ground < 0.9 {
            return;
        }
        let across = ((hi[0] - lo[0]) * way.cos().abs() + (hi[1] - lo[1]) * way.sin().abs()) / 2.0;
        // Points over its width, half of them at the height of a chest and half lower.
        let points: Vec<[f32; 3]> = (0..10).map(|k| { let s = (k / 2) as f32 / 2.0 - 1.0; [middle[0] + way.cos() * across * s * 0.8, ground + if k % 2 == 0 { 0.95f32 } else { 0.6 }.min((top - ground) * 0.8), middle[1] - way.sin() * across * s * 0.8] }).collect();
        let there: Vec<_> = points.iter().filter_map(|p| pixel_of(b, *p).filter(|_| shown(*p, lo, hi))).collect();
        if there.len() < 6 {
            return;
        }
        let own = there.iter().filter(|p| super::cover_sense::hidden_by_own(p.0, p.1, &stood(b))).count() * 2 > there.len();
        out.push(Stands { kind, right: turn_between(me.yaw, way), metres: if kind == Solid::Wall { metres } else { far - across }, wide: 2.0 * across, found: false, under_signs: own });
    };
    for block in b.blocks.iter().filter(|k| matches!(k.solid, Solid::Trunk | Solid::Rock)) {
        if (block.lo[0] - me.x).abs() < 32.0 && (block.lo[1] - me.z).abs() < 32.0 {
            add(block.solid, block.lo, block.hi, block.y[1]);
        }
    }
    for h in b.houses.iter() {
        // The four walls, each by itself.
        for (lo, hi) in [(h.lo, [h.hi[0], h.lo[1]]), ([h.lo[0], h.hi[1]], h.hi), (h.lo, [h.lo[0], h.hi[1]]), ([h.hi[0], h.lo[1]], h.hi)] {
            // As walls are thick and doors stand in them.
            add(Solid::Wall, [lo[0] - 0.3, lo[1] - 0.3], [hi[0] + 0.3, hi[1] + 0.3], h.floor + 2.6);
        }
    }
    out
}

pub fn stood(b: &Battle) -> Stood {
    Stood { third: b.third, stance: b.player().stance, pitch: b.player().pitch, focal: b.focal() }
}

/// A place on a small island by these rules where at least something stands about, and the player on it with his rifle.
pub fn place(seed: u64, config: BattleConfig) -> Battle {
    let mut b = ground(seed ^ 0x636f_7665, config, 500.0);
    b.fighters[1].alive = false;
    b.goes_on = true;
    b.loot.clear();
    for _ in 0..500 {
        let (x, z, yaw) = (b.dice(40.0, 460.0), b.dice(40.0, 460.0), b.dice(-3.1, 3.1));
        if !b.free(x, z) || b.land.height(x, z) < 0.7 {
            continue;
        }
        b.set_down(x, z, yaw);
        if b.nearest_cover((x, z), (x + 60.0 * yaw.sin(), z + 60.0 * yaw.cos()), 18.0).is_some() {
            break;
        }
    }
    let me = &mut b.fighters[0];
    (me.armed, me.mag, me.spare) = (true, 30, 90);
    me.stays_put();
    b
}

/// One pair at a fresh place, by the keys the player has: some steps aside, or up from a crouch.
pub fn measure(seed: u64, config: BattleConfig, up: bool, steps: u32) -> (Measured, Pictures, Battle) {
    let mut b = place(seed, config);
    b.config.streamed = config.streamed;
    measure_here(seed, b, up, steps)
}

/// The same where the player stands.
pub fn measure_here(seed: u64, mut b: Battle, up: bool, steps: u32) -> (Measured, Pictures, Battle) {
    let _ = b.act_unseen(&if up { vec![StepInput::hold(&["c"], 1), StepInput::wait(14)] } else { vec![StepInput::wait(10)] });
    let before = b.frame();
    let from = (b.player().x, b.player().z, b.camera()[1]);
    let right = seed % 2 == 0;
    let act = if up { vec![StepInput::hold(&["c"], 1), StepInput::wait(9)] } else { vec![StepInput { repeat: Repeat(steps), ..StepInput::hold(&[if right { "d" } else { "a" }], 1) }] };
    let _ = b.act_unseen(&act);
    let after = b.frame();
    let me = b.player();
    let side = if right { 1.0 } else { -1.0 };
    let (moved, came, meant) = if up {
        (Moved::Up(super::world::EYE[0] - super::world::EYE[1]), b.camera()[1] - from.2, super::world::EYE[0] - super::world::EYE[1])
    } else {
        let meant = steps as f32 / 30.0 * super::real::SPEED[b.player().stance];
        (Moved::Aside(side * meant), (me.x - from.0).hypot(me.z - from.1), meant)
    };
    let begun = std::time::Instant::now();
    let seen = two_looks(&before, &after, moved, &stood(&b));
    let ms = begun.elapsed().as_secs_f32() * 1000.0;
    let mut m = Measured { seed, refused: seen.as_ref().err().copied(), came, meant, leans: 0.0, truly_leans: if up { 0.0 } else { (b.camera()[1] - from.2) / came.max(0.1) }, ground: 0.0, ms, stands: truly_stand(&b), said: Vec::new() };
    if let Ok(seen) = &seen {
        (m.leans, m.ground) = (seen.leans, seen.ground);
        for u in &seen.uprights {
            let (way, metres) = u.way();
            // Three ways to its middle: one leaf of a gap says nothing.
            let half = (u.wide() * 0.2 / metres.max(0.5)).min(0.1);
            // Behind what is low one crouches: the chest is lower then.
            let over = if u.high < 1.7 { 0.7 } else { 1.0 };
            let mut met: Vec<f32> = [-half, 0.0, half].iter().filter_map(|o| hits_there(&b, way + o, metres, over)).collect();
            met.sort_by(f32::total_cmp);
            let meets = (met.len() >= 2).then(|| met[met.len() / 2]);
            let truly_wide = meets.map_or(0.0, |at| {
                let reach = |side: f32| (1..400).map(|k| k as f32 * 0.02).find(|w| stopped(&b, way + side * (w / at).atan(), at).is_none_or(|t| (t - at).abs() > 0.8 + 0.5 * w)).unwrap_or(8.0);
                reach(1.0) + reach(-1.0)
            });
            let (x, z) = (b.player().x + (b.player().yaw + way).sin() * metres, b.player().z + (b.player().yaw + way).cos() * metres);
            let bush = b.green.as_ref().is_some_and(|g| g.plants.iter().any(|p| (p.x - x).hypot(p.z - z) < p.r + 0.8));
            m.said.push(Said { thing: *u, right: way, metres, wide: u.wide(), meets, truly_wide, bush });
        }
    }
    mark(&mut m);
    (m, Pictures { before, after, seen: seen.ok() }, b)
}

/// Which of the things that stand there were found: something that is said to stop rounds lies over their middle, about as far off.
pub fn mark(m: &mut Measured) {
    for s in &mut m.stands {
        s.found = m.said.iter().filter(|u| u.thing.stops).any(|u| {
            let e = u.thing.ends.map(|e| e[0].atan2(e[1]));
            let more = 0.02 + 0.15 / s.metres.max(1.0);
            if s.kind == Solid::Wall {
                let half = s.wide / 2.0 / (s.metres + 1.0);
                e[1] > s.right - half && e[0] < s.right + half && u.metres > s.metres - 1.5 && u.metres < s.metres + s.wide + 1.5
            } else {
                e[0] - more < s.right && s.right < e[1] + more && (u.metres - s.metres).abs() < 0.8 + 0.12 * s.metres
            }
        });
    }
}

/// How somebody fights at a thing that stops rounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum How {
    /// As it does without any of this.
    Now,
    /// From behind it with a step out and back.
    Steps,
    /// From behind it leaning.
    Leans,
    /// It goes there when it is hit or has to load or heal, and fights as ever.
    Flees,
}

/// Where the player is when a duel begins, and what it knows of its cover.
#[derive(Clone, Copy, Debug)]
pub struct Begins {
    /// Metres beside the cover. 0: it stands behind it already.
    pub beside: f32,
    /// It is told where the cover stands. Else it has its own two pictures.
    pub told: bool,
    /// Seconds after the shot it heard until he is there.
    pub after_s: f32,
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Fought {
    pub seed: u64,
    pub won: bool,
    pub lost: bool,
    pub seconds: f32,
    pub shots: u32,
    pub hits: u32,
    /// Rounds that hit the player.
    pub taken: u32,
    /// Seconds in which something of him could be seen by the other, and how much of him, of those.
    pub showed_s: f32,
    pub showed: f32,
    /// The kind of the cover: 0 trunk, 1 rock, 2 wall; and its half width.
    pub kind: u8,
    pub r: f32,
    pub far: f32,
    pub outs: u32,
    pub came: u32,
    pub pairs: u32,
    pub ms: f32,
}

/// How much of the body of `i` lies open to a round from an eye.
pub fn shows_of(b: &Battle, i: usize, from: [f32; 3]) -> f32 {
    let f = &b.fighters[i];
    let (dx, dz) = (f.x - from[0], f.z - from[2]);
    let far = dx.hypot(dz).max(0.5);
    let side = [dz / far, -dx / far];
    let (mut there, mut open) = (0, 0);
    for (j, k) in (0..11).flat_map(|j| (0..12).map(move |k| (j, k))) {
        let (u, h) = ((j as f32 - 5.0) * 0.14, 0.08 + k as f32 * 0.15);
        let to = [f.x + side[0] * u, f.y + h, f.z + side[1] * u];
        let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let l = d.iter().map(|v| v * v).sum::<f32>().sqrt();
        let d = d.map(|v| v / l);
        if let Some((t, _)) = super::world::hits(from, d, f) {
            there += 1;
            open += u32::from(b.first_block(from, d, t) >= t - 0.01);
        }
    }
    open as f32 / there.max(1) as f32
}

/// The cover of a duel as it truly stands: what kind, its middle, half its width, and its height; of a wall also its ends.
#[derive(Clone, Copy, Debug)]
pub struct Cover {
    pub kind: u8,
    pub place: super::survivor::behind::Place,
}

/// A trunk, a rock or the corner of a house, the player at it, and somebody 25 to 60 metres before it who knows of him as he does of him.
pub fn set_at_cover(seed: u64, config: BattleConfig, level: super::Level, begins: Begins) -> Result<(Battle, Cover), String> {
    use super::survivor::behind::Place;
    let mut b = ground(seed ^ 0x6475_636b, BattleConfig { bots_play: level, ..config }, 500.0);
    b.config.streamed = config.streamed;
    b.loot.clear();
    b.lying.clear();
    b.air = None;
    let kind = [0u8, 1, 0, 2, 1][(seed % 5) as usize];
    let wanted: Vec<(u8, [f32; 2], [f32; 2], f32)> = match kind {
        2 => b.houses.iter().map(|h| (2, h.lo, h.hi, h.floor + 2.6)).collect(),
        k => b.blocks.iter().filter(|c| c.solid == if k == 0 { Solid::Trunk } else { Solid::Rock }).map(|c| (k, c.lo, c.hi, c.y[1])).collect(),
    };
    if wanted.is_empty() {
        return Err("nothing of that kind".into());
    }
    for _ in 0..900 {
        let (kind, lo, hi, top) = wanted[b.dice(0.0, wanted.len() as f32 - 0.01) as usize];
        let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let (way, far) = (b.dice(-3.1, 3.1), b.dice(25.0, 60.0));
        let (t, right) = ([way.sin(), way.cos()], [way.cos(), -way.sin()]);
        let foot = b.land.height(middle[0], middle[1]);
        let place = if kind == 2 {
            // The wall the danger is behind of: the side of the house that looks most away from him.
            let k = usize::from(t[1].abs() > t[0].abs());
            let at = if t[k] > 0.0 { lo[k] - 0.15 } else { hi[k] + 0.15 };
            let ends = [lo[1 - k] - 0.15, hi[1 - k] + 0.15].map(|e| { let mut p = [0.0; 2]; (p[k], p[1 - k]) = (at, e); p });
            Place::told([(ends[0][0] + ends[1][0]) / 2.0, (ends[0][1] + ends[1][1]) / 2.0], (hi[1 - k] - lo[1 - k]) / 2.0, Some(ends), 2.6)
        } else {
            Place::told(middle, (hi[0] - lo[0]) / 2.0, None, (top - foot).min(2.4))
        };
        let from = [middle[0] - t[0] * 12.0, middle[1] - t[1] * 12.0];
        let Some((spot, low)) = super::survivor::behind::spot_behind(&place, way, from) else { continue };
        // Before the edge, not before the middle: so far that he sees the one who leans out at it.
        let foe = [spot[0] + t[0] * far, spot[1] + t[1] * far];
        let on = |b: &Battle, p: [f32; 2]| p[0] > 12.0 && p[1] > 12.0 && p[0] < 488.0 && p[1] < 488.0 && b.land.height(p[0], p[1]) > 0.6 && b.free(p[0], p[1]);
        let start = [spot[0] + right[0] * begins.beside - t[0] * begins.beside * 0.4, spot[1] + right[1] * begins.beside - t[1] * begins.beside * 0.4];
        if !on(&b, spot) || !on(&b, foe) || !on(&b, start) || begins.beside > 0.0 && !b.straight((start[0], start[1]), (spot[0], spot[1])) {
            continue;
        }
        let eye = |b: &Battle, p: [f32; 2], high: f32| [p[0], b.land.height(p[0], p[1]) + high, p[1]];
        let (his, mine) = (eye(&b, foe, 1.62), if low { 1.05 } else { 1.62 });
        let goes = super::lean::eye_goes(low);
        let out = [spot[0] + right[0] * (goes[0] + 0.05), spot[1] + right[1] * (goes[0] + 0.05)];
        // Hidden behind it, and in sight as soon as it leans: a place where the fight can be had from cover at all.
        if !b.blocked(his, eye(&b, spot, mine * 0.74)) || !b.blocked(his, eye(&b, spot, mine)) || b.blocked(eye(&b, out, mine - goes[1]), eye(&b, foe, 1.2)) || b.green.as_ref().is_some_and(|g| g.hides(&b.land, eye(&b, out, mine), eye(&b, foe, 1.2))) {
            continue;
        }
        for (i, p, yaw) in [(0, start, way), (1, foe, way + std::f32::consts::PI)] {
            b.stand(i, (p[0], p[1]), 0);
            let f = &mut b.fighters[i];
            (f.yaw, f.pitch, f.armed, f.mag, f.spare, f.gun, f.goal) = (yaw, 0.0, true, 30, 90, 0, (p[0], p[1]));
            f.goal_y = f.y;
            f.stays_put();
        }
        // Each has just heard the other.
        b.fighters[1].mind.known = Some(super::bots::Known { who: 0, at: (start[0], start[1]), step: 0, seen: false });
        let at = b.fighters[1].chest();
        b.script.push((45, super::SoundKind::Shot, at));
        return Ok((b, Cover { kind, place }));
    }
    Err("no such place".into())
}

/// One against one with cover at hand. The player is told who is where; where its cover stands it is told or finds by itself.
pub fn at_cover(seed: u64, config: BattleConfig, level: super::Level, how: How, begins: Begins, mut each: impl FnMut(&Battle, &super::survivor::Survivor)) -> Result<Fought, String> {
    use super::survivor::behind::Out;
    use super::survivor::{play_on, Survivor, Told};
    let (mut b, cover) = set_at_cover(seed, config, level, begins)?;
    let mut player = Survivor::of(&b.config);
    player.thinks = 2;
    let fights = matches!(how, How::Steps | How::Leans);
    let rules = &mut player.behind;
    rules.out = match how { How::Now | How::Flees => Out::Not, How::Steps => Out::Steps, How::Leans => Out::Leans };
    (rules.settles, rules.seeks, rules.flees, rules.mends, rules.told) = (false, fights, how != How::Now, how == How::Flees, begins.told);
    let (far, way) = { let (a, c) = (&b.fighters[0], &b.fighters[1]); ((a.x - c.x).hypot(a.z - c.z), (c.x - a.x).atan2(c.z - a.z)) };
    player.has_heard_a_shot(way, far);
    let mut end = Fought { seed, kind: cover.kind, r: cover.place.r, far, ..Fought::default() };
    let told = Told { people: true, things: true, ways: true, sounds: true };
    b.lies_open = Some((0, 0.0));
    player.behind.covers.at = [b.player().x, b.player().z];
    let comes = (begins.after_s * 30.0) as u64;
    b.fighters[1].alive = comes == 0;
    while b.step < comes + 30 * 60 && (b.fighters[1].alive || b.fighters[1].fell.is_none()) && b.player().alive {
        if begins.told {
            player.behind.is_told([b.player().x, b.player().z], cover.place);
        }
        // An act at a time.
        let until = b.step + 1;
        play_on(&mut b, &mut player, &mut super::senses::Numb, until, told, false)?;
        each(&b, &player);
        if comes > 0 && b.step >= comes && !b.fighters[1].alive && b.fighters[1].fell.is_none() {
            let at = (b.player().x, b.player().z);
            let step = b.step;
            let he = &mut b.fighters[1];
            he.alive = true;
            he.mind.known = Some(super::bots::Known { who: 0, at, step, seen: false });
        }
    }
    let (t, did) = (b.truth(), player.behind.did);
    (end.won, end.lost, end.seconds, end.shots, end.hits) = (!b.fighters[1].alive && b.player().alive, !b.player().alive, b.step as f32 / 30.0, t.shots, t.hits);
    end.taken = b.under_fire.iter().filter(|u| u.what == "hit").count() as u32;
    let (open, much) = b.lies_open.unwrap_or_default();
    (end.showed_s, end.showed) = (open as f32 / 30.0, much / open.max(1) as f32);
    (end.outs, end.came, end.pairs, end.ms) = (did.outs, did.came, did.pairs, did.ms / did.pairs.max(1) as f32);
    Ok(end)
}

/// Which of the rules of cover are on, by the words of `BATTLE_TRY`: `behind`, `to-cover`, `mends-behind`, `seeks-cover`, `steps-out`, `leans-out`.
pub fn with_rules(player: &mut super::survivor::Survivor, words: &str) {
    use super::survivor::behind::Out;
    let has = |w: &str| words.split(',').any(|v| v == w);
    let b = &mut player.behind;
    (b.settles, b.flees, b.mends, b.seeks) = (has("behind"), has("to-cover"), has("mends-behind"), has("seeks-cover"));
    b.out = if has("leans-out") { Out::Leans } else if has("steps-out") { Out::Steps } else { Out::Not };
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Held {
    pub seed: u64,
    pub alive: bool,
    pub kills: u32,
    pub seconds: f32,
    pub taken: u32,
    pub shots: u32,
    pub hits: u32,
    /// Seconds it stood still, and of these with something solid before it on the side of the danger.
    pub still_s: f32,
    pub covered_s: f32,
    pub outs: u32,
    pub went: [u32; 4],
    pub came: u32,
    pub pairs: u32,
    pub refused: u32,
}

/// Two minutes at a place in the open country with trunks and rocks about and no house near: three come by one after the other and do not know of it.
/// It is told who and what is there and what sounds; the cover it finds by its own pictures.
///
/// `bare`: neither grass nor bushes hide anybody. The bots do not see through blades a hundred metres away; people do, for whom they are not drawn there.
pub fn hold(seed: u64, config: BattleConfig, level: super::Level, words: &str, bare: bool, mut each: impl FnMut(&Battle, &super::survivor::Survivor)) -> Result<Held, String> {
    use super::survivor::{play_on, Survivor, Told};
    const COMES: [u64; 3] = [15, 45, 80];
    let mut b = Battle::new(seed ^ 0x686f_6c64, BattleConfig { size_m: 500.0, bots: 3, like: false, streamed: false, bots_play: level, ..config });
    (b.config.like, b.config.streamed, b.goes_on) = (config.like, config.streamed, true);
    let whole = super::world::Zone { x: 250.0, z: 250.0, r: 300.0 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    b.loot.clear();
    b.lying.clear();
    b.cars.clear();
    let mut found = None;
    for _ in 0..3000 {
        let p = (b.dice(110.0, 390.0), b.dice(110.0, 390.0));
        let far_from_houses = b.houses.iter().all(|h| ((h.lo[0] + h.hi[0]) / 2.0 - p.0).hypot((h.lo[1] + h.hi[1]) / 2.0 - p.1) > 50.0);
        let near = b.blocks.iter().filter(|k| matches!(k.solid, Solid::Trunk | Solid::Rock) && k.y[1] - k.y[0] > 2.0).filter(|k| (4.0..20.0).contains(&((k.lo[0] + k.hi[0]) / 2.0 - p.0).hypot((k.lo[1] + k.hi[1]) / 2.0 - p.1))).count();
        if far_from_houses && near >= 2 && b.free(p.0, p.1) && b.land.height(p.0, p.1) > 0.8 {
            found = Some(p);
            break;
        }
    }
    let here = found.ok_or("no such place")?;
    let mut from = Vec::new();
    for _ in 0..3 {
        let at = (0..400).find_map(|_| Some({ let (w, far) = (b.dice(-3.1, 3.1), b.dice(75.0, 105.0)); (here.0 + w.sin() * far, here.1 + w.cos() * far) }).filter(|p| p.0 > 6.0 && p.1 > 6.0 && p.0 < 494.0 && p.1 < 494.0 && b.free(p.0, p.1) && b.land.height(p.0, p.1) > 0.6));
        from.push(at.ok_or("no way to it")?);
    }
    if bare {
        b.green = b.green.as_ref().map(|g| std::sync::Arc::new(g.mown()));
    }
    let yaw = b.dice(-3.1, 3.1);
    b.stand(0, here, 0);
    let me = &mut b.fighters[0];
    (me.yaw, me.pitch, me.armed, me.mag, me.spare, me.gun, me.medkits) = (yaw, 0.0, true, 30, 150, 0, 2);
    me.stays_put();
    (1..4).for_each(|i| b.fighters[i].alive = false);
    let mut player = Survivor::of(&b.config);
    player.thinks = 2;
    with_rules(&mut player, words);
    let told = Told { people: true, things: true, ways: true, sounds: true };
    let mut came = 0;
    while b.step < 30 * 120 && b.player().alive {
        while came < 3 && b.step >= COMES[came] * 30 {
            let past = b.dice(-12.0, 12.0);
            b.stand(came + 1, from[came], 0);
            let f = &mut b.fighters[came + 1];
            (f.alive, f.armed, f.mag, f.spare, f.gun, f.fell) = (true, true, 30, 90, 0, None);
            f.yaw = (here.0 - f.x).atan2(here.1 - f.z);
            f.goal = (here.0 + past, here.1 - past);
            f.stays_put();
            let to = f.goal;
            b.fighters[came + 1].goal_y = b.land.height(to.0, to.1);
            came += 1;
        }
        let until = b.step + 1;
        play_on(&mut b, &mut player, &mut super::senses::Numb, until, told, false)?;
        each(&b, &player);
    }
    let (t, did) = (b.truth(), player.behind.did);
    Ok(Held { seed, alive: b.player().alive, kills: t.kills, seconds: b.step as f32 / 30.0, taken: b.under_fire.iter().filter(|u| u.what == "hit").count() as u32, shots: t.shots, hits: t.hits, still_s: t.still_s, covered_s: t.still_covered_s, outs: did.outs, went: did.went, came: did.came, pairs: did.pairs, refused: did.refused })
}

/// How far to the right and to the left the player's eye has to go until nothing stands between it and the other's chest; 3 if that is not enough.
pub fn clears(b: &Battle, i: usize) -> [f32; 2] {
    let (me, he) = (b.player(), b.fighters[i].chest());
    let way = (he[0] - me.x).atan2(he[2] - me.z);
    let eye = me.y + super::world::EYE[me.stance.min(2)];
    [1.0, -1.0].map(|side| (0..60).map(|k| k as f32 * 0.05).find(|s| !b.blocked([me.x + way.cos() * s * side, eye, me.z - way.sin() * s * side], he)).unwrap_or(3.0))
}
