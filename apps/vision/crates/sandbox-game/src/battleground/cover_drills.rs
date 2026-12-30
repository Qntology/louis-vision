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
