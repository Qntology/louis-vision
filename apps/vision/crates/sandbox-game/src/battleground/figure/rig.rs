//! Where the arms of somebody are, for the finer figure (persons.rs): what [`people::Pose`] says of his body and of where his gun points is kept, and about it
//! the gun is set into the pocket of his shoulder, the hands are put where there is something to hold, and the elbows where a man has them. Upper arm and
//! forearm have the lengths of a man and nothing else: where a hand cannot reach, the shoulder comes forward, the hand holds nearer, or the gun comes in.

use super::super::moves::soft;
use super::super::real;
use super::super::world::Fighter;
use super::people::{bend, pose_of, Doing, Pose, SHOULDER};
use super::reloads::{self, Frame, Left, Moment, Palm, Right};
use super::solid::{add, cross, dot, frame, len, lerp, mul, sub, unit, V};

/// From the shoulder to the elbow, and from there to the wrist.
pub const UPPER_ARM: f32 = 0.30;
pub const FOREARM: f32 = 0.27;
/// A hand farther from its shoulder than this has a straight arm.
const REACH: f32 = (UPPER_ARM + FOREARM) * 0.975;

/// Where the wrists are for hands that are made about a gun, in its frame; the supporting one beside the place it holds.
pub const GRIP_WRIST: V = [0.021, -0.092, -0.118];
pub const FORE_WRIST: V = [-0.036, -0.076, -0.088];
/// How far before its grip the supporting hand would hold each gun.
const FORE_AT: [f32; 4] = [0.225, 0.215, 0.165, 0.235];

/// From the taking of a grenade until it has left the hand (world.rs).
const THROW_STEPS: u32 = 18;

#[derive(Clone, Copy, Debug)]
pub enum Hand {
    /// About the grip, or under the fore end so far before it.
    Grip,
    Fore(f32),
    /// Made about its palm; `true`: closed.
    Free(Palm, bool),
    /// Where the pose has it, and open or closed as ever.
    Loose(V),
}

#[derive(Clone, Copy, Debug)]
pub struct Rig {
    pub(super) pose: Pose,
    /// Left before right.
    pub shoulder: [V; 2],
    pub elbow: [V; 2],
    pub wrist: [V; 2],
    pub hand: [Hand; 2],
    /// What is done with gun and magazines just now, and the frame of his chest it is said in.
    pub act: Option<Moment>,
    pub chest: Frame,
    pub grenade: Option<V>,
}

/// Whether he has his feet on the ground and nothing else to do with his body: only then the gun is brought to where it is best held.
fn on_his_feet(f: &Fighter, doing: &Doing) -> bool {
    f.vault.is_none() && f.lands.is_none() && f.spreads() <= 0.0 && !f.swims && doing.aloft.is_none() && f.body_of_a_kick().is_none()
}

/// A gun by its grip, way and up, and a place said in its frame.
fn on(gun: (V, V, V), p: V) -> V {
    Frame { o: gun.0, a: frame(gun.1, gun.2) }.at(p)
}

/// So far towards `to`, but never farther than `most`.
fn towards(from: V, to: V, most: f32) -> V {
    let d = sub(to, from);
    let far = len(d);
    if far <= most { to } else { add(from, mul(d, most / far)) }
}

/// The elbow between a shoulder and a wrist, bent towards `to`, and turned outwards just so far that neither it nor the forearm is in the trunk or under
/// the ground. Just so far, and not by steps: else it would leap from one moment to the next.
fn elbow_of(shoulder: V, wrist: V, to: V, out: V, trunk: (V, V), thick: f32) -> V {
    let away = unit(add(out, [0.0, 0.35, 0.0]));
    // Bent towards where the hand is, or away from it, an elbow would not know its side and swing about: then it goes out and back.
    let along = unit(sub(wrist, shoulder));
    let other = unit(add(out, [-0.15 * out[0], -0.35, -0.85]));
    let to = unit(lerp(unit(to), other, soft(0.45, 0.92, dot(along, unit(to)).abs())));
    let bent = |t: f32| {
        let mut end = wrist;
        bend(shoulder, &mut end, UPPER_ARM, FOREARM, unit(lerp(to, away, t)))
    };
    // How far into something it is.
    let into = |e: V| {
        let near = |p: V| {
            let (a, b) = trunk;
            let (u, v) = (sub(b, a), sub(p, a));
            let t = (dot(u, v) / dot(u, u).max(1e-6)).clamp(0.0, 1.0);
            len(sub(v, mul(u, t)))
        };
        (thick + 0.020 - near(e)).max(thick - 0.020 - near(lerp(e, wrist, 0.45))).max(0.050 - e[1])
    };
    if into(bent(0.0)) <= 0.0 {
        return bent(0.0);
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..12 {
        let mid = (lo + hi) / 2.0;
        if into(bent(mid)) > 0.0 { lo = mid } else { hi = mid }
    }
    bent(hi)
}

/// What his hands do besides holding the gun as ever.
pub struct Done {
    pub gun: (V, V, V),
    pub hand: [Hand; 2],
    pub act: Option<Moment>,
    pub grenade: Option<V>,
    /// What he looks at and how much his head turns to it.
    pub looks: Option<(V, f32)>,
    /// The way the firing elbow goes, and how much that counts.
    pub elbow: Option<(V, f32)>,
}

/// How far before its grip the supporting hand holds each gun if it can reach there.
pub fn fore_at(gun: u8) -> f32 {
    FORE_AT[gun as usize % 4]
}

/// The magazines, the grenade and the bandage: one account for what others see of it and for what he sees of it himself. `holds`: how he holds the gun
/// when he does nothing else. `z`: where the supporting hand holds it then. `ground`: how high the ground is.
pub fn does(f: &Fighter, holds: (V, V, V), chest: &Frame, z: f32, lies: f32, on_feet: bool, ground: f32) -> Option<Done> {
    // Nothing of his goes into the ground.
    let above = |mut p: Palm| {
        p.at[1] = p.at[1].max(ground + 0.045);
        p
    };
    if f.throw_left > 0 {
        if !on_feet {
            return None;
        }
        // The rifle goes into the other hand, low before him, and the firing hand throws.
        let t = 1.0 - (f.throw_left as f32 / THROW_STEPS as f32).min(1.0);
        // There and, once the grenade is away, back again: nothing snaps when the throw is over.
        let w = soft(0.0, 0.25, t) * (1.0 - soft(0.68, 0.94, t));
        let low = (chest.at(lerp([0.050, -0.240, 0.200], [0.080, -0.060, 0.280], lies)), unit(chest.way(lerp([-0.45, -0.62, 0.64], [-0.80, 0.0, 0.60], lies))), chest.way([0.10, 0.90, 0.40]));
        let gun = (lerp(holds.0, low.0, w), unit(lerp(holds.1, low.1, w)), unit(lerp(holds.2, low.2, w)));
        let (palm, elbow) = reloads::throwing(t, chest, lies);
        let on_grip = Palm::new(on(gun, [0.022, -0.052, -0.068]), frame(gun.1, gun.2)[2], frame(gun.1, gun.2)[0]);
        let back = soft(0.70, 0.94, t);
        let palm = above(Palm::new(lerp(palm.at, on_grip.at, back), lerp(palm.ahead, on_grip.ahead, back), lerp(palm.back, on_grip.back, back)));
        let grenade = (t < 0.80).then(|| add(palm.at, add(mul(palm.ahead, 0.030), mul(palm.back, -0.034))));
        return Some(Done { gun, hand: [Hand::Fore(z.min(0.20)), Hand::Free(palm, t < 0.80)], act: None, grenade, looks: None, elbow: Some((elbow, soft(0.0, 0.25, t) * (1.0 - soft(0.70, 0.94, t)))) });
    }
    if let Some(h) = reloads::now(f) {
        let m = reloads::moment(&h, f.gun as usize % 4, z, holds, chest, ground, lies);
        let left = match m.left { Left::Fore(z) => Hand::Fore(z), Left::Free(p, shut) => Hand::Free(above(p), shut) };
        let right = match m.right { Right::Grip => Hand::Grip, Right::Free(p, shut) => Hand::Free(above(p), shut) };
        return Some(Done { gun: m.gun, hand: [left, right], looks: Some((m.looks, 0.62 * m.bends)), act: Some(m), grenade: None, elbow: None });
    }
    if f.heal_left > 0 && on_feet && !f.moving {
        // The rifle is let hang, the one arm is wound by the other before him.
        let total = real::HEAL_STEPS as f32;
        let gone = (total - f.heal_left as f32).max(0.0);
        let w = soft(0.0, 18.0, gone) * soft(0.0, 18.0, f.heal_left as f32);
        let hung = (chest.at(lerp([0.135, -0.330, 0.165], [0.230, -0.080, 0.200], lies)), unit(chest.way(lerp([-0.25, -0.90, 0.36], [-0.85, 0.0, 0.52], lies))), chest.way([0.10, 0.40, 0.90]));
        let gun = (lerp(holds.0, hung.0, w), unit(lerp(holds.1, hung.1, w)), unit(lerp(holds.2, hung.2, w)));
        let seconds = gone * super::super::STEP_S;
        let grip_at = (on(holds, [0.022, -0.052, -0.068]), on(holds, [-0.014, -0.052, z - 0.022]));
        let arm = chest.at([-0.015, -0.215, 0.275]);
        let round = chest.at(add([-0.035, -0.190, 0.285], reloads::winds(seconds)));
        let along = frame(holds.1, holds.2)[2];
        let held = above(Palm::new(lerp(grip_at.1, arm, w), lerp(along, chest.way([0.95, 0.05, 0.30]), w), chest.way([0.0, 0.3, 1.0])));
        let winding = above(Palm::new(lerp(grip_at.0, round, w), lerp(along, chest.way([-0.65, -0.30, 0.70]), w), chest.way(lerp([1.0, 0.0, 0.0], [0.35, 0.85, 0.40], w))));
        return Some(Done { gun, hand: [Hand::Free(held, true), Hand::Free(winding, true)], act: None, grenade: None, looks: Some((arm, 0.6 * w)), elbow: None });
    }
    None
}

/// How he holds himself but for a throw, which [`rig`] makes of it: the pose of the plainer figure lets the gun hang and draws back an arm of its own.
pub(super) fn posed(seed: u64, f: &Fighter, who: usize, doing: Doing, lean: [f32; 2]) -> Pose {
    if f.throw_left > 0 && f.armed && !f.swims && on_his_feet(f, &doing) {
        let mut holding = f.clone();
        holding.throw_left = 0;
        return pose_of(seed, &holding, who, doing, lean);
    }
    pose_of(seed, f, who, doing, lean)
}

/// The arms for this pose of somebody who is `broad`.
pub(super) fn rig(pose: Pose, f: &Fighter, doing: Doing, broad: f32) -> Rig {
    let mut pose = pose;
    let up = unit(sub(pose.neck, pose.hips));
    let high = unit(sub(pose.across[1], mul(up, dot(pose.across[1], up))));
    let fore = cross(high, up);
    let side = |k: usize| if k == 0 { -1.0f32 } else { 1.0 };
    let mut shoulder = [0, 1].map(|k| add(add(pose.neck, mul(high, side(k) * (SHOULDER * broad - 0.012))), mul(up, -0.075)));
    let lies = soft(0.0, 1.0, f.level() - 1.0);
    let moves = f.moving;
    // The frame of his chest as he looks: rolled when he leans.
    let mid = lerp(shoulder[0], shoulder[1], 0.5);
    let roll = f.leaning() * super::super::lean::ROLL;
    let (s, c) = roll.sin_cos();
    let chest = Frame { o: mid, a: [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]] };

    let fore_at = FORE_AT[f.gun as usize % 4];
    let gun = pose.gun;
    let mut right_on = gun.is_some_and(|g| len(sub(pose.hand[1], g.0)) < 0.14);
    let mut left_on = gun.is_some_and(|(grip, dir, _)| { let v = sub(pose.hand[0], grip); let z = dot(v, dir); (0.08..0.40).contains(&z) && len(sub(v, mul(dir, z))) < 0.11 });
    if lies >= 0.5 && !moves && f.armed && gun.is_some() {
        (left_on, right_on) = (true, true);
    }
    let on_feet = on_his_feet(f, &doing);
    let raised = if on_feet { soft(0.0, 1.0, doing.raised.clamp(0.0, 1.0)).max(if moves { 0.0 } else { lies }) } else { 0.0 };

    // The butt into the pocket of the shoulder, the cheek on the stock and the eye behind the sights.
    if let Some((grip, dir, gup)) = pose.gun.filter(|_| right_on && raised > 0.0) {
        // The side that reaches for the fore end comes forward with it.
        shoulder[0] = add(shoulder[0], mul(add(mul(fore, 0.040), mul(high, 0.012)), raised));
        shoulder[1] = add(shoulder[1], mul(fore, 0.006 * raised));
        let a = frame(dir, gup);
        let pocket = add(shoulder[1], add(add(mul(a[0], -0.055), mul(a[1], 0.066)), mul(a[2], 0.072)));
        let set = add(pocket, add(mul(a[2], 0.278), mul(a[1], 0.022)));
        let grip = lerp(grip, set, raised);
        pose.gun = Some((grip, dir, gup));
        let sight = add(grip, mul(a[1], 0.072));
        let r = raised * (1.0 - lies);
        // Not far: the head stays where a round meets it.
        pose.head = add(pose.head, [(sight[0] - pose.head[0] - 0.030).clamp(-0.016, 0.018) * r, (sight[1] - pose.head[1] - 0.006).clamp(-0.010, 0.006) * r, 0.008 * r]);
        pose.crown = unit(add(pose.crown, mul(a[0], 0.14 * r)));
    }

    // After a blast near by his hands tremble, and what they hold with them.
    let trembles = reloads::trembles(f.shaken.hold(), doing.clock);
    if let Some(g) = pose.gun {
        pose.gun = Some((add(g.0, trembles), g.1, g.2));
    }

    // What is done with what is in his hands.
    let mut hand = [Hand::Loose(pose.hand[0]), Hand::Loose(pose.hand[1])];
    if right_on {
        hand[1] = Hand::Grip;
    }
    // How far the supporting hand can be before the grip.
    let reaches = |gun: (V, V, V), from: V| {
        let mut z = fore_at;
        while z > 0.150 && len(sub(on(gun, add(FORE_WRIST, [0.0, 0.0, z])), from)) > REACH {
            z -= 0.005;
        }
        z
    };
    if let Some(g) = pose.gun.filter(|_| left_on) {
        let z = reaches(g, shoulder[0]);
        let wrist = on(g, add(FORE_WRIST, [0.0, 0.0, z]));
        shoulder[0] = towards(shoulder[0], wrist, (len(sub(wrist, shoulder[0])) - REACH).clamp(0.0, 0.065));
        // Still too far: the gun comes in to him.
        let short = len(sub(wrist, shoulder[0])) - REACH;
        if short > 0.0 {
            pose.gun = Some((add(g.0, mul(unit(sub(shoulder[0], wrist)), short)), g.1, g.2));
        }
        hand[0] = Hand::Fore(z);
    }
    let (mut act, mut grenade, mut throws) = (None, None, None);
    if let Some(holds) = pose.gun.filter(|_| f.armed && !f.swims) {
        let z = match hand[0] { Hand::Fore(z) => z, _ => reaches(holds, shoulder[0]) };
        if let Some(d) = does(f, holds, &chest, z, lies, on_feet, 0.0) {
            pose.gun = Some(d.gun);
            hand = d.hand;
            (act, grenade, throws) = (d.act, d.grenade, d.elbow);
            if let Some((at, much)) = d.looks {
                pose.looks = unit(lerp(pose.looks, unit(sub(at, pose.head)), much));
            }
            if let Some(m) = act {
                // The weight goes with it, and on his front he rolls off the side he reaches with.
                pose.hips = add(pose.hips, [-0.012 * m.bends * (1.0 - lies), -0.008 * m.bends * (1.0 - lies), 0.0]);
                pose.across[1] = unit(add(pose.across[1], [0.0, 0.22 * m.bends * lies, 0.0]));
                shoulder[0] = add(shoulder[0], [0.0, 0.045 * m.bends * lies, 0.0]);
            }
        }
    }

    // The wrists, and an elbow that a man could have there.
    let mut elbow = [[0.0; 3]; 2];
    let mut wrist = [[0.0; 3]; 2];
    let trunk = (add(pose.hips, mul(up, 0.08)), add(pose.neck, mul(up, -0.10)));
    for k in 0..2 {
        let wants = match (hand[k], pose.gun) {
            (Hand::Grip, Some(g)) => on(g, GRIP_WRIST),
            (Hand::Fore(z), Some(g)) => on(g, add(FORE_WRIST, [0.0, 0.0, z])),
            (Hand::Free(p, _), _) => p.wrist(),
            (Hand::Loose(h), _) => h,
            _ => pose.hand[k],
        };
        if let Hand::Loose(h) = hand[k] {
            let mut end = h;
            elbow[k] = bend(shoulder[k], &mut end, UPPER_ARM, FOREARM + 0.030, pose.elbow_to[k]);
            wrist[k] = lerp(elbow[k], end, 0.9);
            hand[k] = Hand::Loose(end);
            continue;
        }
        // The shoulder reaches a little.
        let short = len(sub(wants, shoulder[k])) - REACH;
        shoulder[k] = towards(shoulder[k], wants, short.clamp(0.0, 0.085));
        let end = towards(shoulder[k], wants, UPPER_ARM + FOREARM - 0.004);
        if len(sub(end, wants)) > 1e-4 {
            if let Hand::Free(p, shut) = hand[k] {
                hand[k] = Hand::Free(Palm { at: add(p.at, sub(end, wants)), ..p }, shut);
            }
        }
        let out = mul(high, side(k));
        // Elbows down: the firing one a hand's breadth off the ribs, the supporting one under the gun.
        let pole = match (k, act.is_some(), raised > 0.5) {
            (0, false, true) => [-0.18, -1.0, 0.04],
            (0, false, false) => [-0.45, -1.0, -0.30],
            (0, true, _) => [-0.55, -1.0, -0.25],
            (_, false, true) => [0.62, -1.0, -0.12],
            (_, false, false) => [0.42, -1.0, -0.55],
            (_, true, _) => [0.55, -1.0, -0.45],
        };
        let pole = if lies > 0.5 { [side(k) * 0.65, -1.0, 0.05] } else { pole };
        let mut pole = if on_feet { chest.way(pole) } else { pose.elbow_to[k] };
        if let Some((way, much)) = throws.filter(|_| k == 1) {
            pole = unit(lerp(unit(pole), way, much));
        }
        // The throwing arm goes round the outside, by ways that were chosen for it.
        elbow[k] = if throws.is_some() && k == 1 && lies < 0.5 { let mut to = end; bend(shoulder[k], &mut to, UPPER_ARM, FOREARM, pole) } else { elbow_of(shoulder[k], end, pole, out, trunk, 0.135 * broad) };
        wrist[k] = end;
    }
    Rig { pose, shoulder, elbow, wrist, hand, act, chest, grenade }
}
