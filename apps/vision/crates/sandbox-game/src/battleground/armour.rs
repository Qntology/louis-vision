//! Helmets and vests of three levels, with `armour_levels`: what each takes off, how long it lasts, who swaps which for which, and where a round meets a head.
//!
//! **Where the numbers come from** (read 2026-12-30): pubg.wiki.gg, pages Helmets and Vests: helmets last 80, 150 and 230 and vests 200, 220 and 250 points of
//! what the round would have done; both take off 30, 40 and 55 of a hundred, all of it down to the last point; a broken vest stays on and takes off a fifth.
//! gamesradar.com/pubg-armor-guide has the same six numbers. That a broken helmet is gone was so here before.
//! **Our own rule:** by gamepressure.com (Reducing damage, an old guide) only the level 3 helmet guards the face; others say every helmet does. With
//! `open_faces` it is as the first says, and the visor lasts for itself. **Assumed:** how long a visor lasts, where a face ends, how often which level lies
//! about, and when a worn one is worth less than another.

use sandbox_world::rng::Rng;
use serde::Serialize;

use super::figure::people;
use super::sound::SoundKind;
use super::survivor::on_trial;
use super::view::{OFFICIAL_BAR, PICK_AT};
use super::world::{turn_between, Battle, BattleConfig, Fighter, Loot, LootKind, HEAD_H};
use super::{StepInput, RAD_PER_COUNT, STEPS_PER_S, STEP_S};
use crate::render::GameFrame;

/// By level, 1 to 3: the part taken off, and what a helmet and a vest stand.
pub const TAKES: [f32; 3] = [0.30, 0.40, 0.55];
pub const HELMETS: [f32; 3] = [80.0, 150.0, 230.0];
pub const VESTS: [f32; 3] = [200.0, 220.0, 250.0];
/// What the visor of a level 3 helmet stands: a second round of a rifle breaks it.
pub const VISOR: f32 = 100.0;
/// What a broken vest still takes off.
const TATTERS: f32 = 0.2;
/// Of ten that lie about so many are of each level.
const LIES: [f32; 3] = [0.5, 0.38, 0.12];
/// Another one has to be so many times as good before it is worth the hands.
const BETTER: f32 = 1.1;
/// Over the middle of the head begins the skull; to a side the face ends so far from where he looks, and a round that comes from farther aside than the
/// last of these does not strike it.
const BROW: f32 = 0.045;
const CHEEK: f32 = 1.05;
const ASIDE: f32 = 1.35;
/// Pieces of a broken one are seen for so many steps.
pub(super) const BITS_LIE: u64 = 4 * STEPS_PER_S as u64;

/// One of them as it lies there or is worn: its level, what it still stands, and what its visor does.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Kit {
    pub level: u8,
    pub left: f32,
    pub visor: f32,
}

fn is_armour(kind: LootKind) -> bool {
    matches!(kind, LootKind::Vest | LootKind::Helmet)
}

impl Kit {
    pub fn new(kind: LootKind, level: u8) -> Self {
        let level = level.clamp(1, 3);
        Kit { level, left: Self::lasts(kind, level), visor: if kind == LootKind::Helmet && level == 3 { VISOR } else { 0.0 } }
    }

    pub fn lasts(kind: LootKind, level: u8) -> f32 {
        let lasts = if kind == LootKind::Helmet { HELMETS } else { VESTS };
        lasts[usize::from(level.clamp(1, 3)) - 1]
    }

    /// The part of it that is left.
    pub fn part(&self, kind: LootKind) -> f32 {
        (self.left / Self::lasts(kind, self.level)).clamp(0.0, 1.0)
    }

    fn takes(&self) -> f32 {
        if self.left > 0.0 { TAKES[usize::from(self.level.clamp(1, 3)) - 1] } else { TATTERS }
    }

    /// What it will still take off before it breaks: by this one is better than another.
    fn worth(&self) -> f32 {
        1.0 + self.takes() * (self.left.max(0.0) + 0.5 * self.visor.max(0.0))
    }
}

/// What a fighter wears beyond what he says of himself: the levels, 0 where nobody asked for one, and his visor.
#[derive(Clone, Copy, Debug, Default)]
pub struct Worn {
    pub helmet: u8,
    pub vest: u8,
    pub visor: f32,
}

/// Where a round meets a head.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HeadPart {
    Face,
    Skull,
    Back,
}

impl HeadPart {
    /// `p`: where the round enters it, `d`: which way it goes.
    pub fn of(f: &Fighter, p: [f32; 3], d: [f32; 3]) -> Self {
        // Said from his feet and as if he stood upright: who leans turns his head with him.
        let (p, d) = if f.leaning() == 0.0 { ([p[0] - f.x, p[1] - f.y, p[2] - f.z], d) } else { f.upright(p, d) };
        let high = p[1] - (f.tall() - f.dips() - HEAD_H / 2.0 - 0.01);
        let (at, from) = (p[0].atan2(p[2]), (-d[0]).atan2(-d[2]));
        // Bent over the rifle he shows the crown, looking up the chin: by a third of how far he looks up or down.
        let brow = BROW + 0.04 * f.pitch.clamp(-1.0, 1.0);
        if high > brow || d[1] < -0.8 {
            HeadPart::Skull
        } else if turn_between(f.yaw, at).abs() < CHEEK && turn_between(f.yaw, from).abs() < ASIDE {
            HeadPart::Face
        } else if turn_between(f.yaw, from).abs() > 1.9 {
            HeadPart::Back
        } else {
            HeadPart::Skull
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Helmet,
    Visor,
    Vest,
}

/// What flies off when one breaks.
#[derive(Clone, Copy, Debug)]
pub struct Bits {
    pub at: [f32; 3],
    pub step: u64,
    /// The way of the round, over the ground.
    pub way: [f32; 2],
    pub piece: Piece,
    pub c: [f32; 3],
}

impl Fighter {
    /// What he wears, if it has a level: else he is drawn and guarded as before there were any.
    pub fn helmet_worn(&self) -> Option<Kit> {
        (self.helmet && self.worn.helmet > 0).then_some(Kit { level: self.worn.helmet, left: self.helmet_left, visor: self.worn.visor })
    }

    pub fn vest_worn(&self) -> Option<Kit> {
        (self.vest && self.worn.vest > 0).then_some(Kit { level: self.worn.vest, left: self.vest_left, visor: 0.0 })
    }

    pub(super) fn wears(&self, kind: LootKind) -> Option<Kit> {
        // Somebody dressed without a level has one of the second.
        let (on, level, left, visor) = if kind == LootKind::Helmet { (self.helmet, self.worn.helmet, self.helmet_left, self.worn.visor) } else { (self.vest, self.worn.vest, self.vest_left, 0.0) };
        on.then_some(Kit { level: if level == 0 { 2 } else { level }, left, visor })
    }

    /// Puts one on; None takes it off.
    pub fn puts(&mut self, kind: LootKind, kit: Option<Kit>) {
        let k = kit.unwrap_or(Kit { level: 0, left: 0.0, visor: 0.0 });
        if kind == LootKind::Helmet {
            (self.helmet, self.helmet_left, self.worn.helmet, self.worn.visor) = (kit.is_some(), k.left, k.level, k.visor);
        } else {
            (self.vest, self.vest_left, self.worn.vest) = (kit.is_some(), k.left, k.level);
        }
    }

    /// The part of a blast that comes through his vest.
    pub(super) fn lets_through(&self) -> f32 {
        self.wears(LootKind::Vest).map_or(1.0, |k| 1.0 - k.takes())
    }
}

impl BattleConfig {
    /// The rules of this file and of kicks.rs, each left out by its word.
    pub(super) fn with_armour(self) -> Self {
        let levels = !on_trial("one-armour");
        BattleConfig { armour_levels: levels, open_faces: levels && !on_trial("whole-helmets"), kicks_doors: !on_trial("no-kicks"), ..self }
    }
}

fn key(l: &Loot) -> (LootKind, u32, u32) {
    (l.kind, l.x.to_bits(), l.z.to_bits())
}

impl Battle {
    /// Every helmet and vest on the island gets its level, by dice of their own.
    pub(super) fn deals_armour(&mut self) {
        if !self.config.armour_levels {
            return;
        }
        let mut dice = Rng::new(self.seed ^ 0x6172_6d6f_7572);
        for l in self.loot.iter().filter(|l| is_armour(l.kind)) {
            let d = dice.next_f32();
            let level = if d < LIES[0] { 1 } else if d < LIES[0] + LIES[1] { 2 } else { 3 };
            self.kits.insert(key(l), Kit::new(l.kind, level));
        }
    }

    /// Which helmet or vest a thing is. Nothing is known of what was laid there without one: it is a new one of the second level.
    pub fn kit_of(&self, l: &Loot) -> Option<Kit> {
        (self.config.armour_levels && is_armour(l.kind)).then(|| self.kits.get(&key(l)).copied().unwrap_or(Kit::new(l.kind, 2)))
    }

    /// Whether the key takes it: a helmet or a vest only in place of one that is worth less.
    pub fn wants(&self, i: usize, l: &Loot) -> bool {
        if matches!(l.kind, LootKind::Helmet | LootKind::Vest) && self.is_known_as_calm(i) {
            return false;
        }
        self.kit_of(l).is_none_or(|k| self.fighters[i].wears(l.kind).is_none_or(|on| k.worth() > on.worth() * BETTER))
    }

    /// Lays one down with what it has left.
    pub fn lays_kit(&mut self, kind: LootKind, kit: Kit, [x, y, z]: [f32; 3]) {
        let l = Loot { kind, x, y, z, taken: false, gun: 0 };
        self.kits.insert(key(&l), kit);
        self.loot.push(l);
    }

    /// Swaps what he wears for what lies there. The old one comes to lie beside his feet.
    pub(super) fn swaps_armour(&mut self, i: usize, l: Loot) {
        let Some(kit) = self.kit_of(&l) else { return };
        let old = self.fighters[i].wears(l.kind);
        self.fighters[i].puts(l.kind, Some(kit));
        if let Some(old) = old.filter(|k| k.left > 0.0) {
            self.lays_kit(l.kind, old, [l.x + 0.02, l.y, l.z + 0.02]);
        }
    }

    /// Whoever falls leaves what he wore.
    pub(super) fn leaves_armour(&mut self, i: usize) {
        if !self.config.armour_levels {
            return;
        }
        let f = &self.fighters[i];
        let (x, y, z) = (f.x, f.y, f.z);
        for (kind, dx, dz) in [(LootKind::Vest, -0.4, 0.1), (LootKind::Helmet, 0.05, -0.45)] {
            if let Some(kit) = self.fighters[i].wears(kind).filter(|k| k.left > 0.0) {
                self.fighters[i].puts(kind, None);
                self.lays_kit(kind, kit, [x + dx, y, z + dz]);
            }
        }
    }

    /// What of a round comes through, and what that costs the helmet, the visor or the vest. `raw`: what it would do to bare skin.
    pub(super) fn through_armour(&mut self, j: usize, raw: f32, head: Option<HeadPart>, legs: bool, way: [f32; 2], round: Option<&super::rounds::Round>) -> f32 {
        let open_faces = self.config.open_faces;
        let v = &mut self.fighters[j];
        let kind = if head.is_some() { LootKind::Helmet } else { LootKind::Vest };
        let Some(kit) = v.wears(kind).filter(|_| !legs) else { return raw };
        let through = raw * (1.0 - round.map_or(kit.takes(), |r| r.stopped(kit.takes(), kit.level)));
        let worn = raw * round.map_or(1.0, |r| r.wears);
        let broke = if head == Some(HeadPart::Face) && open_faces {
            if kit.visor <= 0.0 {
                return raw;
            }
            v.worn.visor -= worn;
            (v.worn.visor <= 0.0).then_some(Piece::Visor)
        } else if head.is_some() {
            v.helmet_left -= worn;
            let gone = v.helmet_left <= 0.0;
            if gone {
                v.puts(LootKind::Helmet, None);
            }
            gone.then_some(Piece::Helmet)
        } else {
            v.vest_left -= worn;
            (kit.left > 0.0 && v.vest_left <= 0.0).then_some(Piece::Vest)
        };
        if let Some(piece) = broke {
            let at = if piece == Piece::Vest { v.chest() } else { v.on_him(v.tall() - v.dips() - 0.12) };
            let (vest, helmet) = people::wears_paint(self.seed, j, kit.level);
            let c = match piece { Piece::Helmet => helmet, Piece::Visor => [150.0, 172.0, 182.0], Piece::Vest => vest };
            let step = self.step;
            self.bits.retain(|b| step - b.step < BITS_LIE);
            self.bits.push(Bits { at, step, way, piece, c });
            self.sound(SoundKind::Crack, j, at);
        }
        through
    }

    /// The two plates beside the health bar: what is worn, its level as marks and what is left of it as a bar. Left, top, width, height and paint.
    pub(super) fn armour_plates(&self) -> Vec<([usize; 4], [f32; 3])> {
        let mut all = Vec::new();
        if !self.config.armour_levels {
            return all;
        }
        for (n, kind) in [LootKind::Helmet, LootKind::Vest].into_iter().enumerate() {
            let Some(kit) = self.player().wears(kind) else { continue };
            let (x, y) = plate_at(n);
            all.push(([x, y, PLATE.0, PLATE.1], DARK));
            all.extend(ICONS[n].iter().map(|r| ([x + r[0], y + r[1], r[2], r[3]], ICON)));
            if n == 0 && kit.visor > 0.0 {
                all.push(([x + 5, y + 11, 8, 4], [110.0, 170.0, 220.0]));
            }
            for k in 0..3 {
                all.push(([x + 20 + k * 11, y + 3, 8, 6], if k < usize::from(kit.level) { [240.0; 3] } else { EMPTY }));
            }
            let part = kit.part(kind);
            let full = if part > 0.0 { (part * BAR as f32).round().max(1.0) as usize } else { 0 };
            all.push(([x + 20, y + 12, BAR, 5], EMPTY));
            all.push(([x + 20, y + 12, full, 5], if part > 0.5 { [226.0; 3] } else if part > 0.2 { [240.0, 200.0, 96.0] } else { [232.0, 92.0, 70.0] }));
        }
        all
    }

    /// Beside the sign for a thing: the level of a better helmet or vest; and in place of it, when all that lies there is worth less than what he wears,
    /// a dull plate with a bar across.
    pub(super) fn armour_sign(&self, shown: Option<&Loot>) -> Vec<([usize; 4], [f32; 3])> {
        let (me, (x, y)) = (self.player(), PICK_AT);
        if !self.config.armour_levels {
            return Vec::new();
        }
        if let Some(l) = shown {
            let level = self.kit_of(l).map_or(0, |k| usize::from(k.level));
            return (0..level).map(|k| ([x + 36 + k * 11, y + 28, 8, 5], LEVELS)).collect();
        }
        self.loot.iter().find(|l| l.in_reach_of(me) && !self.wants(self.me, l)).map_or(Vec::new(), |_| vec![([x, y, 26, 26], DULL), ([x + 4, y + 10, 18, 6], DARK)])
    }
}

const DARK: [f32; 3] = [30.0; 3];
const EMPTY: [f32; 3] = [78.0; 3];
const ICON: [f32; 3] = [150.0, 160.0, 170.0];
const DULL: [f32; 3] = [128.0; 3];
/// Over the open map as well: neither the yellow of the player's mark there nor the white of the zone.
const LEVELS: [f32; 3] = [232.0, 170.0, 112.0];
const PLATE: (usize, usize) = (56, 20);
const BAR: usize = 30;
/// A helmet and a vest, in boxes.
const ICONS: [&[[usize; 4]]; 2] = [&[[5, 4, 8, 3], [3, 6, 12, 5]], &[[3, 3, 4, 5], [11, 3, 4, 5], [4, 7, 10, 10]]];

fn plate_at(n: usize) -> (usize, usize) {
    (OFFICIAL_BAR.0 + OFFICIAL_BAR.2 + 20 + n * 62, 540)
}

// ---- The player's own side of it. From here on nothing is known but pictures and what it did itself. ----

/// What a plate says.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Plate {
    pub level: u32,
    /// The part that is left, 0 to 1.
    pub left: f32,
}

fn near(p: [u8; 3], c: [f32; 3], by: f32) -> bool {
    (0..3).all(|k| (f32::from(p[k]) - c[k]).abs() <= by)
}

/// The plate of the helmet (0) or the vest (1); none when none is there.
pub(super) fn read_plate(frame: &GameFrame, n: usize) -> Option<Plate> {
    let (x, y) = plate_at(n);
    let at = |a: usize, b: usize| frame.pixel((x + a) as u32, (y + b) as u32);
    let rim = [(1, 1), (1, 9), (1, 18), (17, 1), (17, 9), (17, 18), (54, 1), (54, 9), (54, 18), (30, 1), (42, 18), (28, 18)];
    if rim.iter().any(|(a, b)| !near(at(*a, *b), DARK, 42.0)) || !near(at(9, 9), ICON, 48.0) {
        return None;
    }
    let mark = |k: usize| [(23, 5), (24, 5), (23, 6), (24, 6)].iter().map(|(a, b)| i32::from(at(a + k * 11, *b)[1])).sum::<i32>() / 4 > 158;
    let level = (0..3).take_while(|k| mark(*k)).count() as u32;
    let full = (0..BAR).take_while(|a| [13, 14, 15].iter().map(|b| i32::from(at(20 + a, *b)[0])).sum::<i32>() / 3 > 154).count();
    (level > 0).then_some(Plate { level, left: full as f32 / BAR as f32 })
}

/// The sign that what lies at its feet is worth less than what it wears.
pub(super) fn reads_worse(frame: &GameFrame) -> bool {
    let at = |(a, b): (usize, usize)| frame.pixel((PICK_AT.0 + a) as u32, (PICK_AT.1 + b) as u32);
    [(4, 4), (13, 4), (21, 4), (4, 21), (13, 21), (21, 21)].iter().all(|p| near(at(*p), DULL, 26.0)) && [(7, 13), (13, 13), (19, 13)].iter().all(|p| near(at(*p), DARK, 44.0))
}

/// Things it went to and did not want, by where it has gone since: else it would go to an old vest in a room again and again.
#[derive(Clone, Debug, Default)]
pub struct Passed {
    at: [f32; 2],
    places: Vec<([f32; 2], u64)>,
    /// The thing it went to last, and whether its last act was to go there.
    to: Option<[f32; 2]>,
    going: bool,
    /// How far off that thing was when it went, when that was, and how often it has come no nearer since.
    was: Option<(f32, u64)>,
    vain: u32,
}

/// So long it remembers a place, and so near to it a thing is the same one.
const REMEMBERS: u64 = 25 * STEPS_PER_S as u64;
const SAME_M: f32 = 0.9;
/// The sign tells of what lies this near.
const AT_HIS_FEET_M: f32 = 1.8;

impl Passed {
    /// The dull sign shows at its feet.
    pub fn stands_before(&mut self, now: u64) {
        // Not everything about it: a rifle that lies two metres farther on is another thing.
        let at = self.to.filter(|t| (t[0] - self.at[0]).hypot(t[1] - self.at[1]) < AT_HIS_FEET_M).unwrap_or(self.at);
        self.places.retain(|p| now < p.1 + REMEMBERS && (p.0[0] - at[0]).hypot(p.0[1] - at[1]) > 0.5);
        self.places.push((at, now));
    }

    /// It goes to a thing that it sees there.
    pub fn goes_to(&mut self, way: f32, metres: f32) {
        self.to = Some([self.at[0] + way.sin() * metres, self.at[1] + way.cos() * metres]);
        self.going = true;
    }

    /// It is about to go to a thing so many metres off. How often it has now gone there and come no nearer: a chair or a table stands between.
    pub fn in_vain(&mut self, metres: f32, now: u64) -> u32 {
        // One step beside a thing it may look farther off; what was seen a while ago says nothing.
        let held = self.was.is_some_and(|(far, at)| now < at + 2 * STEPS_PER_S as u64 && metres > 0.9 && metres > far - 0.25 && metres < far + 1.5);
        self.vain = if held { self.vain + 1 } else { 0 };
        self.was = Some((metres, now));
        self.vain
    }

    /// It lets that thing be for a while.
    pub fn gives_up(&mut self, now: u64) {
        self.places.extend(self.to.map(|to| (to, now)));
        (self.was, self.vain) = (None, 0);
    }

    /// Whether it went to a thing since it was asked last.
    pub fn was_going(&mut self) -> bool {
        std::mem::take(&mut self.going)
    }

    /// What was of no use may be of use now.
    pub fn forgets(&mut self) {
        self.places.clear();
    }

    pub fn knows(&self, way: f32, metres: f32, now: u64) -> bool {
        let to = [self.at[0] + way.sin() * metres, self.at[1] + way.cos() * metres];
        self.places.iter().any(|p| now < p.1 + REMEMBERS && (p.0[0] - to[0]).hypot(p.0[1] - to[1]) < SAME_M + 0.15 * metres)
    }

    /// Where it stands, by its own steps.
    pub fn stands_at(&self) -> [f32; 2] {
        self.at
    }

    /// It did not come away from there.
    pub fn is_back_at(&mut self, at: [f32; 2]) {
        self.at = at;
    }

    /// What it went to cannot be come to from here, however far off it lies.
    pub fn stands_before_it(&mut self, now: u64) {
        self.places.extend(self.to.map(|to| (to, now)));
    }

    /// Where an act brings it, if nothing stands in its way.
    pub fn goes(&mut self, heading: f32, act: &[StepInput]) {
        let mut way = heading;
        for s in act {
            let (along, aside) = (f32::from(s.has("w")) - f32::from(s.has("s")), f32::from(s.has("d")) - f32::from(s.has("a")));
            for _ in 0..s.repeat.0 {
                way += if s.has("LeftAlt") { 0.0 } else { s.dx as f32 * RAD_PER_COUNT };
                if along != 0.0 || aside != 0.0 {
                    let (to, far) = (way + aside.atan2(along), if s.has("LeftShift") { 6.0 } else { 4.6 } * STEP_S);
                    self.at = [self.at[0] + to.sin() * far, self.at[1] + to.cos() * far];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::player::{read_signs, Signs};
    use super::super::real::Bullet;
    use super::super::video::streamed;
    use super::*;

    fn island(config: BattleConfig) -> Battle {
        let mut b = Battle::new(3, BattleConfig { bots: 2, size_m: 800.0, ..config });
        b.sets_up(Vec::new());
        b.set_down(400.0, 400.0, 0.0);
        b
    }

    /// One round of the first rifle at the head or the chest of number 1, who looks at the player or, turned, elsewhere. What it took of his health.
    fn shot(b: &mut Battle, up: f32, turned: f32) -> f32 {
        b.stand(1, (400.0, 412.0), 0);
        b.fighters[1].yaw = std::f32::consts::PI + turned;
        b.fighters[1].legs = Default::default();
        let to = [400.0, b.fighters[1].y + up, 412.0];
        b.bullets.push(Bullet::leaves(0, [400.0, to[1], 402.0], [0.0, 0.0, 1.0], super::super::real::GUNS[0]));
        (0..4).for_each(|_| b.fly_bullets());
        100.0 - b.fighters[1].health
    }

    const CHEST: f32 = 1.2;
    const FACE: f32 = 1.6;
    const CROWN: f32 = 1.73;

    #[test]
    fn each_level_takes_its_part_and_lasts_as_long_as_published() {
        let mut b = island(BattleConfig::official_close());
        let bare = shot(&mut b, CHEST, 0.0);
        assert!((bare - 40.0).abs() < 0.1, "{bare}");
        for level in 1..=3u8 {
            let mut left = Kit::new(LootKind::Vest, level).left;
            b.fighters[1].puts(LootKind::Vest, Some(Kit::new(LootKind::Vest, level)));
            let mut n = 0;
            while left > 0.0 {
                let harm = shot(&mut b, CHEST, 0.0);
                assert!((harm / bare - 1.0 + TAKES[level as usize - 1]).abs() < 0.01, "level {level}: {harm} of {bare}");
                left -= bare;
                n += 1;
                assert!((b.fighters[1].vest_left - left).abs() < 0.1 && b.fighters[1].vest);
            }
            assert_eq!(n, [5, 6, 7][level as usize - 1]);
            assert!(b.bits.last().is_some_and(|p| p.piece == Piece::Vest) && b.noises.iter().any(|n| n.kind == SoundKind::Crack), "it is seen and heard");
            assert!((shot(&mut b, CHEST, 0.0) / bare - 0.8).abs() < 0.01, "a broken one takes a fifth");
        }
        // From behind the head: a shell of every level, till it is gone.
        for (level, rounds) in [(1u8, 1), (2, 2), (3, 3)] {
            b.fighters[1].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, level)));
            for n in 1..=rounds {
                b.fighters[1].health = 1e6;
                assert!(b.fighters[1].helmet);
                shot_back(&mut b);
                assert_eq!(b.fighters[1].helmet, n < rounds, "level {level}, round {n}");
            }
        }
    }

    fn shot_back(b: &mut Battle) {
        shot(b, FACE, std::f32::consts::PI);
    }

    #[test]
    fn a_face_is_guarded_by_a_visor_alone_and_only_from_before() {
        let head = |config: BattleConfig, level: u8, up: f32, turned: f32| {
            let mut b = island(config);
            b.fighters[1].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, level)));
            let harm = shot(&mut b, up, turned);
            (harm, b.fighters[1].helmet_worn())
        };
        let (close, whole) = (BattleConfig::official_close(), BattleConfig { open_faces: false, ..BattleConfig::official_close() });
        // 94 points of a round in the head: through an open face all of it.
        for level in 1..=2u8 {
            let (face, kit) = head(close, level, FACE, 0.0);
            assert!((face - 94.0).abs() < 0.5 && kit.is_some_and(|k| k.part(LootKind::Helmet) == 1.0), "level {level}: {face}, {kit:?}");
            for (up, turned) in [(CROWN, 0.0), (FACE, 3.1), (FACE, 1.6), (FACE, -1.6)] {
                let (harm, _) = head(close, level, up, turned);
                assert!((harm / 94.0 - 1.0 + TAKES[level as usize - 1]).abs() < 0.01, "level {level} at {up}, turned {turned}: {harm}");
            }
            let (harm, _) = head(whole, level, FACE, 0.0);
            assert!((harm / 94.0 - 1.0 + TAKES[level as usize - 1]).abs() < 0.01, "by the other rule the helmet guards all of the head");
        }
        // The visor takes it, wears for itself, and is gone with the second round.
        let mut b = island(close);
        b.fighters[1].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, 3)));
        for (round, harm, visor) in [(1, 94.0 * 0.45, 6.0f32), (2, 94.0 * 0.45, -88.0), (3, 94.0, -88.0)] {
            assert!((shot(&mut b, FACE, 0.0) - harm).abs() < 0.5, "round {round}");
            let kit = b.fighters[1].helmet_worn().expect("the shell stays");
            assert!((kit.visor - visor).abs() < 0.5 && kit.left == HELMETS[2], "round {round}: {kit:?}");
        }
        assert!(b.bits.len() == 1 && b.bits[0].piece == Piece::Visor);
    }

    #[test]
    fn a_head_is_told_apart_by_where_the_round_goes_and_where_he_looks() {
        let mut f = island(BattleConfig::official_close()).fighters[1].clone();
        (f.x, f.y, f.z, f.pitch) = (0.0, 0.0, 0.0, 0.0);
        for yaw in [0.0f32, 0.9, 2.2, -1.4] {
            f.yaw = yaw;
            let from = |turn: f32, up: f32| {
                let (s, c) = (yaw + turn).sin_cos();
                let (o, d) = ([s * 5.0, up, c * 5.0], [-s, 0.0, -c]);
                let (t, head) = super::super::world::hits(o, d, &f).unwrap();
                assert!(head);
                HeadPart::of(&f, [o[0] + d[0] * t, up, o[2] + d[2] * t], d)
            };
            assert_eq!([from(0.0, FACE), from(0.5, FACE), from(-0.5, 1.55), from(0.0, CROWN), from(1.6, FACE), from(3.1, FACE), from(-2.6, FACE)], [HeadPart::Face, HeadPart::Face, HeadPart::Face, HeadPart::Skull, HeadPart::Skull, HeadPart::Back, HeadPart::Back], "yaw {yaw}");
            // The same of who leans: what goes for the middle of his face meets his face.
            for lean in [1.0f32, -1.0, 0.5] {
                f.lean = lean;
                let part = |turn: f32| {
                    let (to, (s, c)) = (f.on_him(FACE), (yaw + turn).sin_cos());
                    let (o, d) = ([to[0] + s * 5.0, to[1], to[2] + c * 5.0], [-s, 0.0, -c]);
                    let (t, head) = super::super::world::hits(o, d, &f).unwrap();
                    assert!(head);
                    HeadPart::of(&f, [0, 1, 2].map(|k| o[k] + d[k] * t), d)
                };
                // From the side he leans to: on the other his own shoulder stands before it.
                assert_eq!([part(0.0), part(1.6 * lean.signum()), part(3.1)], [HeadPart::Face, HeadPart::Skull, HeadPart::Back], "yaw {yaw} lean {lean}");
            }
            f.lean = 0.0;
        }
    }

    #[test]
    fn one_swaps_for_a_better_one_the_old_one_lies_there_and_who_falls_leaves_his() {
        let mut b = island(BattleConfig::official_close());
        let at = [400.3, b.player().y, 400.3];
        let f = || StepInput::hold(&["f"], 1);
        let half = Kit { left: 100.0, ..Kit::new(LootKind::Vest, 2) };
        b.fighters[0].puts(LootKind::Vest, Some(half));
        // Worth less: the key does not take it, and the screen says so.
        b.lays_kit(LootKind::Vest, Kit { left: 60.0, ..Kit::new(LootKind::Vest, 3) }, at);
        let signs = read_signs(&b.frame());
        assert!(!signs.can_pick && signs.worse && read_signs(&streamed(&b.frame(), 10.0)).worse);
        b.act_unseen(&[f(), StepInput::wait(1)]).unwrap();
        assert_eq!(b.player().vest_worn(), Some(half));
        // Of the same level but new.
        b.lays_kit(LootKind::Vest, Kit::new(LootKind::Vest, 2), at);
        let signs = read_signs(&b.frame());
        assert!(signs.can_pick && !signs.worse);
        b.act_unseen(&[f(), StepInput::wait(1)]).unwrap();
        assert_eq!(b.player().vest_worn(), Some(Kit::new(LootKind::Vest, 2)));
        let old = b.loot.iter().filter(|l| !l.taken).filter_map(|l| b.kit_of(l)).collect::<Vec<_>>();
        assert!(old.contains(&half) && old.len() == 2, "{old:?}");
        // Not back again.
        b.act_unseen(&[f(), StepInput::wait(1)]).unwrap();
        assert_eq!(b.player().vest_worn(), Some(Kit::new(LootKind::Vest, 2)));
        // A bot obeys the same, and leaves what it has when it falls.
        b.fighters[1].puts(LootKind::Helmet, Some(Kit { left: 33.0, ..Kit::new(LootKind::Helmet, 3) }));
        let new = Kit::new(LootKind::Helmet, 1);
        assert!(b.wants(1, &Loot { kind: LootKind::Vest, x: 0.0, y: 0.0, z: 0.0, taken: false, gun: 0 }));
        let before = b.loot.len();
        b.fall(1, super::super::world::DeathCause::Shot);
        let left = b.loot[before..].iter().find(|l| l.kind == LootKind::Helmet).copied().expect("his helmet");
        assert_eq!(b.kit_of(&left), Some(Kit { left: 33.0, ..Kit::new(LootKind::Helmet, 3) }));
        assert!(!b.fighters[1].helmet && new.worth() < Kit::new(LootKind::Helmet, 2).worth());
    }

    #[test]
    fn levels_move_nothing_on_the_island_and_reach_no_other_rules() {
        let (with, without) = (BattleConfig { bots: 5, ..BattleConfig::official_close() }, BattleConfig { bots: 5, armour_levels: false, open_faces: false, kicks_doors: false, ..BattleConfig::official_close() });
        let (a, b) = (Battle::new(12, with), Battle::new(12, without));
        let places = |b: &Battle| b.loot.iter().map(|l| (l.kind, l.x, l.y, l.z, l.gun)).collect::<Vec<_>>();
        assert!(places(&a) == places(&b) && b.kits.is_empty() && a.fighters.iter().zip(&b.fighters).all(|(p, q)| (p.x, p.z, p.yaw) == (q.x, q.z, q.yaw)));
        let of = |level: u8| a.loot.iter().filter_map(|l| a.kit_of(l)).filter(|k| k.level == level).count() as f32;
        let all = of(1) + of(2) + of(3);
        println!("{} pieces of armour, {} {} {} of the levels", all, of(1), of(2), of(3));
        assert!(all > 300.0 && (of(1) / all - LIES[0]).abs() < 0.08 && (of(3) / all - LIES[2]).abs() < 0.05);
        for other in [BattleConfig::default(), BattleConfig::official_like()] {
            assert!(!other.armour_levels && !other.open_faces && !other.kicks_doors);
        }
        let old: BattleConfig = serde_json::from_str(r#"{"size_m":800.0,"bots":9,"first_wait_s":60.0}"#).unwrap();
        assert!(!old.armour_levels && !old.open_faces && !old.kicks_doors);
    }

    #[test]
    fn the_plates_say_level_and_wear_and_hide_no_sign_clean_or_through_a_stream() {
        let mut asked = 0;
        for (k, health) in [100.0f32, 71.0, 30.0, 8.0].into_iter().enumerate() {
            let mut b = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_close() });
            b.set_down(2040.0 + k as f32 * 90.0, 2040.0, k as f32);
            let me = &mut b.fighters[0];
            (me.health, me.armed, me.mag, me.spare, me.medkits, me.grenades) = (health, true, 17, 45, 2, 1);
            let bare = [b.clear_frame(), streamed(&b.clear_frame(), 10.0)].map(|f| read_signs(&f));
            assert!(bare.iter().all(|s| s.helmet.is_none() && s.vest.is_none() && !s.worse));
            for (n, (helmet, vest)) in [(Some((1u8, 1.0f32)), None), (Some((3, 0.4)), Some((1, 0.75))), (None, Some((2, 0.12))), (Some((2, 0.9)), Some((3, 0.55)))].into_iter().enumerate() {
                let kit = |kind: LootKind, of: Option<(u8, f32)>| of.map(|(l, p)| { let k = Kit::new(kind, l); Kit { left: k.left * p, ..k } });
                b.fighters[0].puts(LootKind::Helmet, kit(LootKind::Helmet, helmet));
                b.fighters[0].puts(LootKind::Vest, kit(LootKind::Vest, vest));
                for open in [false, true] {
                    b.map_open = open;
                    let clear = b.clear_frame();
                    for (frame, was) in [(clear.clone(), bare[0]), (streamed(&clear, 10.0), bare[1])] {
                        let said = read_signs(&frame);
                        for (plate, of) in [(said.helmet, helmet), (said.vest, vest)] {
                            assert_eq!(plate.map(|p| p.level), of.map(|o| u32::from(o.0)), "case {n}, map {open}");
                            assert!(plate.is_none_or(|p| (p.left - of.unwrap().1).abs() < 0.07), "case {n}: {plate:?} and not {of:?}");
                            asked += 1;
                        }
                        if !open {
                            assert_eq!(Signs { helmet: None, vest: None, ..said }, was);
                        }
                    }
                }
            }
        }
        assert_eq!(asked, 128);
        // A broken vest is still on.
        let mut b = island(BattleConfig::official_close());
        b.fighters[0].puts(LootKind::Vest, Some(Kit { left: -3.0, ..Kit::new(LootKind::Vest, 2) }));
        assert_eq!(read_signs(&b.frame()).vest, Some(Plate { level: 2, left: 0.0 }));
    }

    #[test]
    fn no_plate_is_read_where_none_is() {
        let mut b = Battle::new(9, BattleConfig { bots: 1, ..BattleConfig::official_close() });
        for k in 0..60 {
            b.set_down(500.0 + (k % 10) as f32 * 300.0, 700.0 + (k / 10) as f32 * 440.0, k as f32);
            b.loot.clear();
            let s = read_signs(&if k % 2 == 0 { b.clear_frame() } else { streamed(&b.clear_frame(), 10.0) });
            assert!(s.helmet.is_none() && s.vest.is_none() && !s.worse, "place {k}");
        }
    }

    #[test]
    fn it_does_not_go_back_to_a_thing_it_did_not_want() {
        let mut p = Passed::default();
        p.goes(0.0, &[StepInput::hold(&["w"], 60)]);
        p.stands_before(100);
        // On for three seconds, and then it looks back at it.
        p.goes(0.0, &[StepInput::hold(&["w", "LeftShift"], 60)]);
        assert!(p.knows(std::f32::consts::PI, 12.0, 200) && !p.knows(std::f32::consts::PI, 5.0, 200) && !p.knows(1.0, 12.0, 200));
        assert!(!p.knows(std::f32::consts::PI, 12.0, 100 + REMEMBERS), "it forgets");
        // The sign tells of nothing that is out of reach: what it goes to and has not come to is not refused.
        let mut p = Passed::default();
        p.goes_to(0.0, 2.1);
        p.stands_before(100);
        assert!(!p.knows(0.0, 2.1, 110), "{p:?}");
        // What lies beside the unwanted thing is still wanted.
        let mut p = Passed::default();
        p.goes_to(0.0, 3.0);
        p.goes(0.0, &[StepInput::hold(&["w"], 14)]);
        p.stands_before(100);
        let ahead = 3.0 - 14.0 * 4.6 * STEP_S;
        assert!(p.knows(0.0, ahead, 110) && !p.knows(std::f32::consts::FRAC_PI_2, 2.1, 110), "{p:?}");
    }
}
