//! A door is kicked in, with `kicks_doors`: left shift and `f` together before a shut one. It flies open away from him in a tenth of a second, is heard
//! over the village, throws back whoever stands right behind it, breaks the panes it strikes, and costs strength; till his foot is down again he can
//! neither go nor shoot. All of it is our own: the original has shut doors broken by rounds and fists. Numbers here are assumed: the times are those of a
//! hard front kick, about a third of a second from the ground to the wood.
//!
//! **Why these keys.** Both are in [`super::KEYS`]. `f` alone opens a door at the press, so holding it could only kick a door that is open by then, or make the
//! quiet way later for everybody. Left shift is the key for haste, changes `f` nowhere, and is no key that swallows others as control and alt do. Where
//! doors cannot be kicked the same two keys just open it.

use sandbox_world::rng::hash2;

use super::climb::{along, Body, Over};
use super::doors::{HALF_THICK, TALL};
use super::legs::Legs;
use super::moves::{soft, Landing, Lands};
use super::sound::SoundKind;
use super::world::{turn_between, Battle, Fighter, Solid};
use super::STEP_S;

type V = [f32; 3];

/// Steps of a kick, the one at which his heel strikes, and those in which the door then swings all the way.
pub const LASTS: u32 = 14;
pub const STRIKES: u32 = 6;
pub(super) const FLIES_OPEN: u32 = 3;
/// How far before the door he stands for it: at best, at least and at most. And steps he may take to get there, at how many metres a second.
const STANDS_M: f32 = 0.98;
const LEAST_M: f32 = 0.7;
const MOST_M: f32 = 1.14;
const COMES: u32 = 14;
const COMES_M_PER_S: f32 = 4.2;
/// Where his heel strikes: so high over the floor, and so far from the free edge, beside the lock.
const HIGH: f32 = 1.02;
const BESIDE: f32 = 0.2;
/// Of ten doors so many give at the first kick; every one does at the second.
const GIVES_FIRST: u64 = 7;
/// Whoever is struck by the leaf: harm, metres a second at first, and for how many steps he goes back.
const HARM: f32 = 8.0;
const THROWN_M_PER_S: f32 = 5.0;
const THROWN: u32 = 8;
/// The part of his strength it takes. A leap over a sill takes half of that.
pub const LEGS_KICK: f32 = 0.12;
/// How far his foot comes down before him.
const LANDS_M: f32 = 0.34;
/// How near a pane has to be to the leaf that strikes it.
const STRIKES_PANES_M: f32 = 0.16;
/// So far behind a door somebody may be believed to stand for it to be worth a kick: the leaf reaches a metre, and nobody hears to the inch.
const RIGHT_BEHIND_M: f32 = 1.7;
/// The player hears him so far from itself, two metres before the door at most.
pub(super) const HEARS_BEHIND_M: f32 = 3.6;
/// Heard by bots from so far.
pub(super) const HEARD_M: f32 = 110.0;

#[derive(Clone, Copy, Debug)]
pub struct Kick {
    door: usize,
    /// Steps he may still take to come to his place; then the steps since his foot left the ground.
    comes: u32,
    gone: u32,
    /// The way he kicks, where his heel strikes, which foot it is, and where both stood when he began.
    way: f32,
    at: V,
    foot: usize,
    from: [[f32; 2]; 2],
}

/// What his boots do and what a door did to him.
#[derive(Clone, Copy, Debug, Default)]
pub struct Boots {
    pub kick: Option<Kick>,
    /// Thrown back: which way, and steps left.
    thrown: Option<(f32, u32)>,
}

impl Kick {
    pub(super) fn strikes(&self) -> bool {
        self.comes == 0
    }

    /// How much of him is the kick: he goes over into it from how he stood, and back.
    fn part(&self) -> f32 {
        let t = self.gone as f32;
        soft(0.0, 2.5, t) * (1.0 - soft(10.0, LASTS as f32, t))
    }
}

impl Fighter {
    /// He stands on one leg, the other at the door.
    pub fn is_kicking(&self) -> bool {
        self.boots.kick.is_some_and(|k| k.strikes())
    }

    /// How far his body is turned from where he looks, to the door.
    pub(super) fn turned_to_kick(&self) -> Option<f32> {
        self.boots.kick.filter(Kick::strikes).map(|k| turn_between(self.yaw, k.way) * k.part())
    }

    /// All of him at this moment of a kick, as seen from his own place and turned as his body is; how much of that holds; and which foot kicks.
    pub(super) fn body_of_a_kick(&self) -> Option<(Body, f32, usize)> {
        let k = self.boots.kick.filter(Kick::strikes)?;
        let (t, side) = (k.gone as f32, if k.foot == 1 { 1.0f32 } else { -1.0 });
        let yaw = self.yaw + self.turned_to_kick()?;
        let (sin, cos) = yaw.sin_cos();
        let own = |p: [f32; 2]| { let (dx, dz) = (p[0] - self.x, p[1] - self.z); [dx * cos - dz * sin, dx * sin + dz * cos] };
        let strike = { let p = own([k.at[0], k.at[2]]); [p[0], k.at[1] - self.y, p[1]] };
        let mut hips = along(&[(0.0, [0.0, 0.93, 0.0]), (3.0, [-side * 0.045, 0.9, -0.03]), (6.0, [-side * 0.03, 0.93, 0.13]), (7.5, [-side * 0.03, 0.92, 0.16]), (9.6, [-side * 0.02, 0.89, 0.1]), (12.4, [0.0, 0.88, 0.07]), (14.0, [0.0, 0.91, 0.03])], t);
        // No higher than the leg he stands on reaches.
        let on = own(k.from[1 - k.foot]);
        let (ox, oz) = (on[0] - hips[0] + side * 0.095, on[1] - hips[2]);
        hips[1] = hips[1].min(0.09 + (0.84f32.powi(2) - ox * ox - oz * oz).max(0.2).sqrt());
        // Drawn back as the leg goes out, over the foot again as it comes down.
        let lean = along(&[(0.0, [0.06, 0.0, 0.0]), (3.0, [0.02, side * -0.05, 0.0]), (6.0, [-0.24, side * -0.1, 0.0]), (8.0, [-0.2, side * -0.1, 0.0]), (9.8, [0.06, side * -0.03, 0.0]), (12.4, [0.12, 0.0, 0.0]), (14.0, [0.05, 0.0, 0.0])], t);
        let (across, neck, head, crown, up) = Over::trunk(hips, [lean[0], lean[1], side * 0.2 * soft(1.0, 6.0, t) * (1.0 - soft(8.0, 12.4, t))], 0.0);
        // The hip of the leg that kicks goes with it.
        let round = -side * 0.6 * soft(2.0, 6.0, t) * (1.0 - soft(7.8, 11.8, t));
        let r = [round.cos(), 0.0, -round.sin()];
        let on = (0..3).map(|n| r[n] * up[n]).sum::<f32>();
        let pelvis = unit(std::array::from_fn(|n| r[n] - up[n] * on));
        let (stood, from) = (own(k.from[1 - k.foot]), own(k.from[k.foot]));
        let down = own(k.lands(self));
        // Knee to the chest, heel to the wood, back to the knee and down.
        let ankle = [strike[0], strike[1] + 0.035, strike[2] - 0.085];
        let foot = along(&[(0.0, [from[0], 0.09, from[1]]), (1.2, [from[0] * 0.8 + side * 0.03, 0.24, from[1] * 0.6]), (3.4, [side * 0.11, 0.7, 0.24]), (6.0, ankle), (7.2, [ankle[0], ankle[1] + 0.01, ankle[2] + 0.05]), (9.4, [side * 0.13, 0.62, 0.45]), (12.4, [down[0], 0.09, down[1]]), (14.0, [down[0], 0.09, down[1]])], t);
        let toe = along(&[(0.0, [side * 0.2, 0.0, 1.0]), (1.4, [side * 0.1, -0.7, 0.7]), (3.4, [side * 0.12, 0.35, 0.95]), (6.0, [side * 0.22, 0.96, 0.28]), (7.6, [side * 0.22, 0.9, 0.34]), (9.4, [side * 0.12, 0.1, 1.0]), (12.4, [side * 0.12, 0.06, 1.0]), (14.0, [side * 0.12, 0.0, 1.0])], t);
        // On the ball of the foot that stands the heel comes round.
        let pivots = 0.55 * soft(1.5, 6.0, t) * (1.0 - soft(8.0, 12.4, t));
        let stands_toe = unit([-side * (0.2 + pivots), 0.0, 1.0]);
        let up_part = soft(1.0, 3.4, t) * (1.0 - soft(9.4, 12.4, t));
        let knee = unit([side * (0.2 + 0.18 * up_part), 0.75 * up_part, 1.0 - 0.35 * up_part]);
        // The arm of the other side comes before him, that of the kicking one swings back.
        let swings = soft(1.5, 6.0, t) * (1.0 - soft(7.4, 11.6, t));
        let arm = |s: f32| { let fore = if s == side { 0.12 - 0.34 * swings } else { 0.14 + 0.22 * swings }; [neck[0] + s * (0.24 + 0.1 * swings), neck[1] - 0.45 + 0.2 * swings, neck[2] + fore] };
        let mut all = Body {
            hips, neck, head, crown, across: [pelvis, across[1]], looks: unit([0.0, -0.14, 1.0]),
            hand: [arm(-1.0), arm(1.0)], elbow_to: [unit([-0.7, -0.6, -0.5]), unit([0.7, -0.6, -0.5])],
            foot: [[stood[0], 0.09, stood[1]]; 2], knee_to: [unit([-side * 0.3, 0.0, 1.0]); 2], toe: [stands_toe; 2],
        };
        (all.foot[k.foot], all.knee_to[k.foot], all.toe[k.foot]) = (foot, knee, unit(toe));
        Some((all, k.part(), k.foot))
    }
}

fn unit(v: V) -> V {
    let long = v.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
    v.map(|c| c / long)
}

impl Kick {
    /// Where his foot comes down: a stride before him.
    fn lands(&self, f: &Fighter) -> [f32; 2] {
        let (s, c) = self.way.sin_cos();
        let aside = if self.foot == 1 { 0.13 } else { -0.13 };
        [f.x + s * LANDS_M + c * aside, f.z + c * LANDS_M - s * aside]
    }
}

impl Battle {
    /// Where the heel of somebody strikes a leaf, and the place on the ground from which it does.
    fn before_the_lock(&self, i: usize, d: usize) -> (V, [f32; 2]) {
        let (f, door) = (&self.fighters[i], self.door(d));
        let leaf = door.stands(0.0);
        let side = if door.sees(f.x, f.z).0 >= 0.0 { 1.0 } else { -1.0 };
        let p = [0, 1].map(|k| leaf.hinge[k] + leaf.along[k] * (leaf.wide - BESIDE) + leaf.face[k] * side * HALF_THICK);
        ([p[0], leaf.floor + HIGH, p[1]], [0, 1].map(|k| p[k] + leaf.face[k] * side * STANDS_M))
    }

    /// Begins to kick in a shut door. False: he cannot just now.
    pub(super) fn kicks_in(&mut self, i: usize, d: usize) -> bool {
        let f = &self.fighters[i];
        if !self.config.kicks_doors || f.boots.kick.is_some() || f.stance == 2 || f.swims || f.has_no_hand() || f.throw_left > 0 || !self.is_shut(d) || self.doors[d].opens || self.in_works() && self.wants_key(d).is_some() {
            return false;
        }
        let (at, _) = self.before_the_lock(i, d);
        let f = &mut self.fighters[i];
        (f.stance, f.reload_left, f.heal_left) = (0, 0, 0);
        f.boots.kick = Some(Kick { door: d, comes: COMES, gone: 0, way: (at[0] - f.x).atan2(at[2] - f.z), at, foot: 1, from: [[0.0; 2]; 2] });
        true
    }

    /// One step of what his boots do, and of being thrown back.
    pub(super) fn boots_go(&mut self, i: usize) {
        self.goes_back(i);
        let Some(mut k) = self.fighters[i].boots.kick else { return };
        if !self.fighters[i].alive || self.fighters[i].lands.is_some() || self.fighters[i].vault.is_some() || self.fighters[i].flies > 3 {
            self.fighters[i].boots.kick = None;
            return;
        }
        if k.comes > 0 {
            let (at, to) = self.before_the_lock(i, k.door);
            let f = &self.fighters[i];
            let (dx, dz) = (to[0] - f.x, to[1] - f.z);
            let (off, here) = (dx.hypot(dz), (f.x, f.z));
            let upright = f.level() < 0.2;
            k.comes -= 1;
            // A little aslant does as well as squarely.
            let (ax, az) = (at[0] - f.x, at[2] - f.z);
            let aslant = turn_between(ax.atan2(az), (at[0] - to[0]).atan2(at[2] - to[1])).abs();
            let mut there = off < 0.07 || (0.86..1.08).contains(&ax.hypot(az)) && aslant < 0.32;
            if !there {
                self.sets_his_feet(i, dx.atan2(dz), COMES_M_PER_S.min(off / STEP_S));
                let f = &self.fighters[i];
                there = (f.x - here.0).hypot(f.z - here.1) < 0.02;
            }
            let f = &self.fighters[i];
            let far = (at[0] - f.x).hypot(at[2] - f.z);
            let opened = !self.is_shut(k.door) || self.doors[k.door].opens;
            if opened || k.comes == 0 && !((LEAST_M..MOST_M).contains(&far) && upright) || there && !(LEAST_M..MOST_M).contains(&far) {
                self.fighters[i].boots.kick = None;
                return;
            }
            if (there || k.comes == 0) && upright {
                self.stands_to_kick(i, &mut k, at);
            }
            self.fighters[i].boots.kick = Some(k);
            return;
        }
        k.gone += 1;
        self.fighters[i].moving = false;
        // However he came there, he stands now.
        let goes = &mut self.fighters[i].legs.goes;
        *goes = (*goes - STEP_S / 0.22).max(0.0);
        self.fighters[i].boots.kick = Some(k);
        if k.gone == STRIKES {
            self.strikes_the_door(i, k);
        } else if k.gone >= LASTS {
            let f = &mut self.fighters[i];
            let mut feet = k.from;
            feet[k.foot] = k.lands(f);
            f.legs = Legs::stand_at(feet, [f.x, f.z], f.legs);
            f.boots.kick = None;
        }
    }

    /// He is at his place: the foot that is farther before him, or on the ground if only one is, carries him.
    fn stands_to_kick(&mut self, i: usize, k: &mut Kick, at: V) {
        let rests = super::figure::people::feet_at_rest(0.0, self.fighters[i].raised);
        let f = &mut self.fighters[i];
        (k.comes, k.at, k.way, f.moving) = (0, at, (at[0] - f.x).atan2(at[2] - f.z), false);
        let (s, c) = f.yaw.sin_cos();
        let feet = if f.legs.set { f.legs.at } else { rests.map(|p| [f.x + p[0] * c + p[1] * s, f.z + p[1] * c - p[0] * s]) };
        let (ws, wc) = k.way.sin_cos();
        // As far as it is from under him.
        let off = |p: [f32; 2], side: f32| { let (dx, dz) = (p[0] - f.x, p[1] - f.z); let (r, u) = (dx * wc - dz * ws, dx * ws + dz * wc); (r - side * 0.08).hypot(u - 0.02) };
        let swings = |n: usize| if f.legs.set && f.legs.swing[n] > 0.0 { 0.5 } else { 0.0 };
        k.foot = usize::from(off(feet[0], -1.0) + swings(0) <= off(feet[1], 1.0) + swings(1));
        // A foot that comes to stand far off he could not lean on.
        let on = 1 - k.foot;
        let (dx, dz) = (feet[on][0] - f.x, feet[on][1] - f.z);
        let far = dx.hypot(dz);
        let keeps = (0.36 / far.max(0.36)).min(1.0);
        k.from = feet;
        k.from[on] = [f.x + dx * keeps, f.z + dz * keeps];
    }

    fn strikes_the_door(&mut self, i: usize, k: Kick) {
        if self.config.legs_tire {
            let a = &mut self.fighters[i].arms;
            a.legs = (a.legs - LEGS_KICK).max(0.0);
        }
        self.sound(SoundKind::Kick, i, k.at);
        self.in_his_seat(i, |b| b.tally.kicks += 1);
        let (door, d) = (*self.door(k.door), k.door);
        let outside = door.sees(self.fighters[i].x, self.fighters[i].z).0 >= 0.0;
        if !self.is_shut(d) {
            return;
        }
        if !self.swinging.contains(&(d as u32)) {
            self.swinging.push(d as u32);
        }
        let gives = self.gives_at_once(d);
        let s = &mut self.doors[d];
        (s.struck, s.inward) = (true, outside);
        if !gives {
            // It shakes in its frame.
            (s.part, s.opens, s.shakes) = (0.14, false, true);
            return;
        }
        (s.opens, s.hard, s.shakes) = (true, true, false);
        // On the island a lock gives way with the door. Those of the works are of steel, and nobody kicks them.
        self.breaks_the_lock(d);
        self.in_his_seat(i, |b| b.tally.doors += 1);
        self.throws_back(i, d, outside);
        self.leaf_breaks_panes(i, d);
    }

    /// Everybody whom the leaf strikes as it flies.
    fn throws_back(&mut self, by: usize, d: usize, outside: bool) {
        let door = *self.door(d);
        let leaf = door.stands(0.0);
        let away = if outside { -1.0 } else { 1.0 };
        for j in 0..self.fighters.len() {
            let f = &self.fighters[j];
            let (dx, dz) = (f.x - leaf.hinge[0], f.z - leaf.hinge[1]);
            let (s, deep) = (dx * leaf.along[0] + dz * leaf.along[1], (dx * leaf.face[0] + dz * leaf.face[1]) * away);
            if j == by || !f.alive || (f.y - leaf.floor).abs() > 1.2 || !(-0.1..leaf.wide + 0.35).contains(&s) || !(0.0..leaf.wide + 0.1).contains(&deep) || s.hypot(deep) > leaf.wide + 0.3 || f.vault.is_some() || self.is_in_the_air(j) || self.drives_of(j).is_some() {
                continue;
            }
            let way = (leaf.face[0] * away).atan2(leaf.face[1] * away);
            let f = &mut self.fighters[j];
            (f.reload_left, f.heal_left, f.throw_left, f.boots) = (0, 0, 0, Boots { kick: None, thrown: Some((way, THROWN)) });
            // Down on hands and feet, and slowly up again.
            f.lands = Some(Landing { how: Lands::Hard, left: Lands::Hard.steps(), way: f.yaw, spread: 0.0, hung: false });
            self.hurt(j, by, HARM);
            self.is_hit(j, by);
            self.feels_hit(j, by);
        }
    }

    fn goes_back(&mut self, i: usize) {
        let Some((way, left)) = self.fighters[i].boots.thrown else { return };
        let f = &self.fighters[i];
        let far = THROWN_M_PER_S * STEP_S * left as f32 / THROWN as f32;
        let (x, z) = (f.x + way.sin() * far, f.z + way.cos() * far);
        if f.alive && self.is_free_at(x, z, self.support(x, z, f.y)) {
            let f = &mut self.fighters[i];
            (f.x, f.z) = (x, z);
        }
        self.fighters[i].boots.thrown = (left > 1).then_some((way, left - 1));
    }

    /// The panes that the leaf strikes on its way or beside its doorway.
    fn leaf_breaks_panes(&mut self, by: usize, d: usize) {
        let door = *self.door(d);
        let inward = self.doors[d].inward;
        let mut struck = Vec::new();
        for part in [0.35f32, 0.7, 1.0] {
            let leaf = door.stands(if inward { -part } else { part });
            for id in self.ids_around(door.at[0], door.at[2], 3.0).filter(|i| self.blocks[*i as usize].solid == Solid::Glass && !self.broken.contains(i)) {
                let b = &self.blocks[id as usize];
                let touches = b.y[0] < leaf.floor + TALL && b.y[1] > leaf.floor && (0..=10).any(|k| {
                    let p = [0, 1].map(|a| leaf.hinge[a] + leaf.along[a] * leaf.wide * k as f32 / 10.0);
                    (p[0].clamp(b.lo[0], b.hi[0]) - p[0]).hypot(p[1].clamp(b.lo[1], b.hi[1]) - p[1]) < STRIKES_PANES_M
                });
                if touches {
                    struck.push((id, leaf.face));
                }
            }
        }
        for (id, face) in struck {
            let b = self.blocks[id as usize];
            let mid = [(b.lo[0] + b.hi[0]) / 2.0, (b.y[0].max(door.at[1]) + b.y[1].min(door.at[1] + TALL)) / 2.0, (b.lo[1] + b.hi[1]) / 2.0];
            // Struck squarely, from the side the leaf comes from.
            let n = if b.hi[0] - b.lo[0] > b.hi[1] - b.lo[1] { [0.0, if face[1] < 0.0 { 1.0 } else { -1.0 }] } else { [if face[0] < 0.0 { 1.0 } else { -1.0 }, 0.0] };
            self.breaks_panes([mid[0] - n[0] * 0.2, mid[1], mid[2] - n[1] * 0.2], [n[0], 0.0, n[1]], 0.4, by);
        }
    }

    /// Whether a bot that has to go through a shut door kicks it in: somebody has just hit it or is after it, somebody is behind the door, or the zone does
    /// not wait. Those who know nothing open every door quietly.
    pub(super) fn wants_to_kick(&self, i: usize, d: usize) -> bool {
        let f = &self.fighters[i];
        if !self.config.kicks_doors || !f.armed || !f.mind.level.knows_how() || self.config.legs_tire && f.arms.legs < LEGS_KICK {
            return false;
        }
        let door = self.door(d);
        let mine = door.sees(f.x, f.z).0;
        let recent = |at: u64, s: u64| self.step < at + s * 30;
        let behind = f.mind.known.is_some_and(|k| {
            let (out, aside) = door.sees(k.at.0, k.at.1);
            // Right behind it, so that the leaf strikes him: before whoever stands farther off he would be on one leg, and lost nearly every time (drills).
            out * mine < 0.0 && out.abs() < RIGHT_BEHIND_M && aside.abs() < RIGHT_BEHIND_M && recent(k.step, 6)
        });
        f.mind.hit_at.is_some_and(|at| recent(at, 3)) || behind || self.is_late(i)
    }
}

/// For pictures and tests: a shut single door with level ground on both sides that gives at the first kick, seen from outside or from the room, and the way
/// from it to there.
impl Battle {
    pub fn a_door_to_kick(&self, inside: bool) -> Option<(usize, f32)> {
        (0..self.doors.len()).find_map(|d| {
            let door = self.door(d);
            let out = if inside { door.out + std::f32::consts::PI } else { door.out };
            let place = |far: f32| [door.at[0] + out.sin() * far, door.at[1], door.at[2] + out.cos() * far];
            let level = |far: f32| { let p = place(far); let y = self.support(p[0], p[2], p[1]); (y - p[1]).abs() < 0.12 && self.is_free_at(p[0], p[2], y) };
            let clear = !self.loot.iter().any(|l| (l.x - door.at[0]).hypot(l.z - door.at[2]) < 4.0);
            (door.twin.is_none() && clear && self.gives_at_once(d) && [0.7, 1.0, 1.4, 1.9, 2.5, -0.7, -1.2, -2.0, -2.8].iter().all(|f| level(*f))).then_some((d, out))
        })
    }

    /// The middle of what a door shuts, on the floor.
    pub fn door_at(&self, d: usize) -> [f32; 3] {
        self.door(d).at
    }

    /// The way out through it, and half of how wide it is.
    pub fn door_way(&self, d: usize) -> (f32, f32) {
        (self.door(d).out, self.door(d).half)
    }

    fn gives_at_once(&self, d: usize) -> bool {
        self.doors[d].struck || hash2(self.seed ^ 0x6b69_636b, d as i32, 3) % 10 < GIVES_FIRST
    }
}

impl Fighter {
    /// For pictures: he does nothing for a while.
    pub fn lets_him_stand(&mut self) {
        (self.blind, self.heal_left, self.medkits) = (9000, 9000, 0);
        self.mind.known = None;
    }
}

#[cfg(test)]
mod tests {
    use super::super::figure::people::{bend, pose_of, somebody};
    use super::super::player::read_signs;
    use super::super::{check_act, BattleConfig, Level, StepInput};
    use super::*;

    fn island(config: BattleConfig) -> Battle {
        Battle::new(3, BattleConfig { bots: 2, size_m: 800.0, bots_play: Level::High, ..config })
    }

    /// The player so far before a shut door that gives at the first kick, with a rifle; number 1 so far behind it, asleep.
    fn before(inside: bool, far: f32, behind: f32) -> (Battle, usize, f32) {
        let mut b = island(BattleConfig::official_close());
        let (d, out) = b.a_door_to_kick(inside).expect("a door");
        let at = b.door_at(d);
        b.set_down(at[0] + out.sin() * far, at[2] + out.cos() * far, out + std::f32::consts::PI);
        b.fighters[0].y = b.support(b.fighters[0].x, b.fighters[0].z, at[1] + 0.1);
        (b.fighters[0].armed, b.fighters[0].mag, b.third) = (true, 30, false);
        b.stand(1, (at[0] - out.sin() * behind, at[2] - out.cos() * behind), 0);
        b.fighters[1].y = b.support(b.fighters[1].x, b.fighters[1].z, at[1] + 0.1);
        b.fighters[1].lets_him_stand();
        b.fighters[2].alive = false;
        b.loot.clear();
        (b, d, out)
    }

    fn keys() -> StepInput {
        StepInput::hold(&["LeftShift", "f"], 1)
    }

    /// Steps from the key to the kick, to an open door for feet, to all of it, and to a free hand.
    fn kicks(b: &mut Battle, d: usize) -> [u32; 4] {
        check_act(&[keys()]).unwrap();
        b.act_unseen(&[keys()]).unwrap();
        let mut at = [0; 4];
        for step in 1..60 {
            let done = [b.truth().doors_kicked > 0, !b.is_shut(d), b.doors[d].part >= 1.0, at[0] > 0 && !b.player().has_no_hand()];
            (0..4).filter(|k| done[*k] && at[*k] == 0).collect::<Vec<_>>().into_iter().for_each(|k| at[k] = step);
            b.act_unseen(&[StepInput { buttons: vec!["0".into()], ..Default::default() }]).unwrap();
            if b.player().has_no_hand() { assert_eq!(b.player().mag, 30, "he shoots on one leg") }
        }
        at
    }

    #[test]
    fn a_kicked_door_flies_open_away_from_him_and_he_cannot_shoot_till_his_foot_is_down() {
        for inside in [false, true] {
            let (mut b, d, _) = before(inside, 1.0, 3.0);
            let at = kicks(&mut b, d);
            println!("inside {inside}: struck, passable, open, free hands after {at:?} steps");
            assert!((STRIKES..=STRIKES + 3).contains(&at[0]) && at[1] <= at[0] + 2 && at[2] <= at[0] + FLIES_OPEN && at[3] > at[2] + 2, "{at:?}");
            assert!(b.doors[d].inward != inside && b.truth().doors_opened == 1);
            assert!(b.player().mag < 30);
            // It stands where a round is stopped by it, and lets one through the gap.
            let door = *b.door(d);
            let gap = |b: &Battle| b.first_solid([door.at[0] + door.out.sin() * 0.6, door.at[1] + 1.2, door.at[2] + door.out.cos() * 0.6], [-door.out.sin(), 0.0, -door.out.cos()], 1.2) > 1.1;
            assert!(gap(&b) && b.is_free_at(door.at[0], door.at[2], door.at[1]));
            // And it can be shut again, and opened quietly.
            b.fighters[1].alive = false;
            b.goes_on = true;
            let to = b.door_at(d);
            b.fighters[0].yaw = (to[0] - b.player().x).atan2(to[2] - b.player().z);
            b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(20)]).unwrap();
            assert!(b.is_shut(d) && !b.doors[d].inward);
        }
    }

    #[test]
    fn the_quiet_way_is_as_it_was_and_haste_kicks_nothing_where_doors_cannot_be_kicked() {
        let (mut b, d, _) = before(false, 1.0, 3.0);
        b.act_unseen(&[StepInput::hold(&["f"], 1)]).unwrap();
        assert!(b.doors[d].opens && b.player().boots.kick.is_none() && b.noises.iter().any(|n| n.kind == SoundKind::Door) && !b.noises.iter().any(|n| n.kind == SoundKind::Kick));
        b.act_unseen(&[StepInput::wait(14)]).unwrap();
        assert!(b.doors[d].part == 1.0 && !b.doors[d].inward);
        let (mut b, d, _) = before(false, 1.0, 3.0);
        b.config.kicks_doors = false;
        b.act_unseen(&[keys()]).unwrap();
        assert!(b.doors[d].opens && b.player().boots.kick.is_none());
        // Beside a thing on the ground haste means the door, and `f` alone the thing.
        for (press, kicked) in [(keys(), true), (StepInput::hold(&["f"], 1), false)] {
            let (mut b, _, _) = before(false, 1.0, 3.0);
            let at = (b.player().x, b.player().z);
            b.lay(super::super::world::LootKind::Medkit, at);
            b.act_unseen(&[press]).unwrap();
            assert_eq!((b.player().boots.kick.is_some(), b.player().medkits), (kicked, u32::from(!kicked)));
        }
    }

    #[test]
    fn a_door_gives_at_the_first_or_the_second_kick() {
        let mut b = island(BattleConfig::official_close());
        let (mut first, mut all) = (0, 0);
        for d in 0..b.doors.len() {
            let door = *b.door(d);
            let k = Kick { door: d, comes: 0, gone: STRIKES, way: 0.0, at: door.at, foot: 1, from: [[0.0; 2]; 2] };
            (b.fighters[0].x, b.fighters[0].z) = (door.at[0] + door.out.sin(), door.at[2] + door.out.cos());
            b.strikes_the_door(0, k);
            all += 1;
            assert!((1.0 - b.fighters[0].arms.legs - LEGS_KICK).abs() < 1e-5 || d > 0, "it costs strength");
            first += u32::from(b.doors[d].opens);
            if !b.doors[d].opens {
                // Somebody close behind it does not open it by standing there.
                let him = &mut b.fighters[1];
                (him.x, him.y, him.z, him.health) = (door.at[0] - 0.35 * door.out.sin(), door.at[1], door.at[2] - 0.35 * door.out.cos(), 100.0);
                (0..4).for_each(|_| b.swing_doors());
                assert!(b.doors[d].part == 0.0, "it only shook");
                b.strikes_the_door(0, k);
                assert!(b.doors[d].opens, "the second kick");
            }
        }
        assert!(all > 60 && (first as f32 / all as f32 - 0.7).abs() < 0.13, "{first} of {all}");
    }

    #[test]
    fn whoever_stands_right_behind_it_is_thrown_back_and_out_of_the_fight_for_a_moment() {
        for (behind, thrown) in [(0.7, true), (1.0, true), (2.4, false)] {
            let (mut b, d, out) = before(false, 1.0, behind);
            let was = (b.fighters[1].x, b.fighters[1].z);
            b.fighters[1].armed = true;
            b.fighters[1].mag = 30;
            b.act_unseen(&[keys(), StepInput::wait(STRIKES + 12)]).unwrap();
            let f = &b.fighters[1];
            let back = (f.x - was.0) * -out.sin() + (f.z - was.1) * -out.cos();
            assert_eq!(f.lands.is_some() && f.health < 100.0, thrown, "{behind} m behind it");
            assert!(!thrown || (0.25..1.2).contains(&back), "thrown {back} m");
            let mag = f.mag;
            b.fire(1, 0.0);
            assert_eq!(b.fighters[1].mag == mag, thrown);
            assert!(!b.is_shut(d));
        }
    }

    #[test]
    fn it_is_heard_much_farther_than_a_door_that_is_opened_and_by_bots_too() {
        let hears = |kick: bool, far: f32| {
            let mut b = island(BattleConfig::official_close());
            b.sets_up(Vec::new());
            b.set_down(400.0, 400.0, 0.0);
            b.make_sound(if kick { SoundKind::Kick } else { SoundKind::Door }, 7, [400.0, 2.0, 400.0 + far], b.step + 1);
            b.act_unseen(&[StepInput::wait(30)]).unwrap();
            b.mixer.heard.iter().any(|h| matches!(h.kind, SoundKind::Kick | SoundKind::Door))
        };
        assert!(hears(true, 120.0) && hears(false, 15.0) && !hears(false, 40.0));
        let mut b = island(BattleConfig::official_close());
        b.sets_up(Vec::new());
        b.set_down(300.0, 300.0, 0.0);
        b.stand(1, (400.0, 400.0), 0);
        b.fighters[2].alive = false;
        (b.fighters[1].armed, b.fighters[1].yaw, b.fighters[1].goal) = (true, 0.0, (400.0, 400.0));
        b.sound(SoundKind::Kick, 0, [400.0, 2.0, 330.0]);
        b.act_unseen(&[StepInput::wait(7)]).unwrap();
        assert!(b.fighters[1].mind.known.is_some_and(|k| k.who == 0), "seventy metres away it says that somebody is there");
    }

    #[test]
    fn a_pane_beside_the_door_breaks_when_the_leaf_strikes_it() {
        // A leaf that lies flat on the wall outside with a pane in it.
        let mut b = island(BattleConfig::official_close());
        let (d, _) = b.a_door_to_kick(true).expect("a door");
        let door = *b.door(d);
        let leaf = door.stands(1.0);
        let p = [leaf.hinge[0] + leaf.along[0] * 0.6, leaf.hinge[1] + leaf.along[1] * 0.6];
        let mut blocks = b.blocks.as_ref().clone();
        let id = blocks.iter().position(|b| b.solid == Solid::Glass).unwrap();
        blocks[id] = super::super::world::Block { lo: p.map(|v| v - 0.06), hi: p.map(|v| v + 0.06), y: [door.at[1] + 0.9, door.at[1] + 1.9], solid: Solid::Glass };
        b.blocks = std::sync::Arc::new(blocks);
        b.goes_in_the_grid(id as u32, p);
        (b.fighters[0].x, b.fighters[0].z) = (door.at[0] - door.out.sin(), door.at[2] - door.out.cos());
        let before = b.broken.len();
        b.doors[d].struck = true;
        b.strikes_the_door(0, Kick { door: d, comes: 0, gone: STRIKES, way: 0.0, at: door.at, foot: 1, from: [[0.0; 2]; 2] });
        assert!(b.broken.contains(&(id as u32)) && b.broken.len() == before + 1);
    }

    #[test]
    fn he_kicks_as_people_do_one_foot_planted_the_heel_beside_the_lock_and_no_joint_leaps() {
        for (inside, far, armed) in [(false, 1.0, true), (false, 1.7, true), (true, 1.3, false), (false, 0.6, false)] {
            let (mut b, d, _) = before(inside, far, 3.0);
            b.fighters[0].armed = armed;
            b.act_unseen(&[StepInput::wait(8), keys()]).unwrap();
            let name = format!("inside {inside}, from {far} m, armed {armed}");
            let mut before: Option<Vec<V>> = None;
            let (mut planted, mut struck, mut steps) = (None::<V>, false, 0);
            for _ in 0..45 {
                let f = b.player().clone();
                let m = somebody(b.seed, &f, 0, b.doing(0), [0.0; 2], 0.0);
                let now: Vec<V> = m.all.iter().flat_map(|s| s.ends).map(|e| m.world(e.0)).collect();
                if let Some(was) = &before {
                    let most = was.iter().zip(&now).map(|(a, c)| (0..3).map(|n| (a[n] - c[n]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max);
                    let n = (0..now.len()).max_by(|a, c| { let d = |n: &usize| (0..3).map(|k| (was[*n][k] - now[*n][k]).powi(2)).sum::<f32>(); d(a).total_cmp(&d(c)) }).unwrap();
                    assert!(most < 0.52, "{name}: {most} m in a step at {:?}, {:?} from {:?} to {:?}, look {}, step {}", f.boots.kick, m.all[n / 2].paint.kind, was[n], now[n], f.yaw, b.step);
                }
                before = Some(now);
                if let Some(k) = f.boots.kick.filter(Kick::strikes) {
                    steps += 1;
                    let pose = pose_of(b.seed, &f, 0, b.doing(0), [0.0; 2]);
                    let yaw = f.yaw + b.body_turns(0);
                    let world = |p: V| { let (s, c) = yaw.sin_cos(); [f.x + p[0] * c + p[2] * s, f.y + p[1], f.z - p[0] * s + p[2] * c] };
                    let ankle = |n: usize| {
                        let side = if n == 1 { 1.0 } else { -1.0 };
                        let hip = [0, 1, 2].map(|a| pose.hips[a] + pose.across[0][a] * side * 0.095);
                        let mut end = pose.foot[n];
                        bend(hip, &mut end, 0.43, 0.42, pose.knee_to[n]);
                        world(end)
                    };
                    let on = ankle(1 - k.foot);
                    let was = *planted.get_or_insert(on);
                    assert!((0..3).all(|n| (on[n] - was[n]).abs() < 0.012), "{name}: the foot he stands on slides from {was:?} to {on:?} at {}", k.gone);
                    if k.gone == STRIKES {
                        struck = true;
                        let heel = ankle(k.foot);
                        let off = [heel[0] - k.at[0], heel[2] - k.at[2]];
                        assert!(off[0].hypot(off[1]) < 0.14 && (heel[1] - f.y - HIGH).abs() < 0.12, "{name}: his ankle {off:?} from the place beside the lock, {} m up", heel[1] - f.y);
                    }
                }
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
            }
            assert!(struck && steps == LASTS && !b.is_shut(d), "{name}: {steps} steps");
        }
    }

    #[test]
    fn he_sees_his_own_boot_and_the_sign_for_the_door_goes() {
        let (mut b, _, _) = before(false, 1.0, 3.0);
        b.fighters[0].pitch = -0.25;
        assert_eq!(read_signs(&b.frame()).door, Some(true));
        b.act_unseen(&[keys(), StepInput::wait(STRIKES + 3)]).unwrap();
        assert!(b.player().is_kicking());
        let with = b.clear_frame();
        let mut other = b.clone();
        other.fighters[0].boots.kick = None;
        let without = other.clear_frame();
        let apart = with.rgb.chunks(3).zip(without.rgb.chunks(3)).filter(|(a, c)| a.iter().zip(c.iter()).any(|(p, q)| p.abs_diff(*q) > 14)).count();
        assert!(apart > 1500, "only {apart} points of his leg");
        assert!(super::super::senses::people_shown(&b).iter().all(|p| p.who != 0));
    }

    #[test]
    fn a_player_chased_or_late_kicks_and_one_who_knows_of_nobody_opens_softly() {
        use super::super::survivor::{play_on, Survivor, Told};
        let all = Told { people: true, things: true, ways: true, sounds: true };
        let goes = |hurt: bool, softly: bool| {
            let (mut b, _, _) = before(false, 1.5, 3.0);
            b.fighters[1].alive = false;
            b.goes_on = true;
            let mut player = Survivor::of(&BattleConfig { kicks_doors: !softly, ..b.config });
            player.wants_in(b.step, hurt);
            let until = b.step + 40;
            play_on(&mut b, &mut player, &mut super::super::senses::Numb, until, all, false).unwrap();
            (b.truth().doors_kicked, b.truth().doors_opened)
        };
        assert_eq!((goes(true, false), goes(false, false), goes(true, true)), ((1, 1), (0, 1), (0, 1)));
    }
}
