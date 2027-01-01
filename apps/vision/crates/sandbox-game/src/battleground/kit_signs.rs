//! What the screen says about guns and parts, how that is read, and how each sight is drawn. All of it stands where nothing stood before.

use super::kit::{Find, Parts, Piece, DOT, GRIP, HOLO, MAGAZINE, MUZZLE, RAIL, SIGHT, SIX, SLOTS, THREE, TWO};
use super::view::{read_number, View, FRAME_H, FRAME_W, PICK_AT};
use super::Battle;
use crate::render::GameFrame;

const W: usize = FRAME_W as usize;
const H: usize = FRAME_H as usize;
const PLATE: [f32; 3] = [30.0; 3];
const WHITE: [f32; 3] = [240.0; 3];
const INK: [u8; 3] = [240; 3];

/// On the left of what he can throw, where neither the open map nor the plates of helmet and vest reach: two rows, one for each gun, and beside them the power of the sight and the lamp.
pub(super) const PLATE_AT: (usize, usize, usize, usize) = (112, 534, 134, 40);
/// Right end of the first number of a row, of the second, of the third, the tops of both rows and the size of a dot.
const FIRST: usize = PLATE_AT.0 + 32;
const REST: usize = FIRST + 50;
/// The rounds in that gun.
const ROUNDS: usize = REST + 28;
const TOPS: [usize; 2] = [PLATE_AT.1 + 3, PLATE_AT.1 + 22];
const DOT_PX: usize = 3;
const POWER_AT: (usize, usize, usize) = (PLATE_AT.0 + 128, TOPS[0], DOT_PX);
const LAMP_AT: (usize, usize) = (PLATE_AT.0 + 116, TOPS[1] + 1);
const LAMP_ON: [f32; 3] = [255.0, 214.0, 90.0];
const LAMP_OFF: [f32; 3] = [112.0, 116.0, 124.0];
/// Beside the sign that something can be taken up: what it is.
const FOUND_AT: (usize, usize) = (PICK_AT.0 + 92, PICK_AT.1);

/// Behind that, on a plate of its own: one figure, 1 to 4 the gun it is for, 5 whatever has a rail. So far off that no figure of the other runs into it.
const MAKE_AT: (usize, usize, usize, usize) = (FOUND_AT.0 + 54, FOUND_AT.1, 20, 26);
const MAKE_END: (usize, usize, usize) = (MAKE_AT.0 + 14, MAKE_AT.1 + 5, DOT_PX);
/// Rounds have no number of their own: there it stands close to their picture, where that number would be.
const ROUNDS_MAKE_LEFT: usize = FOUND_AT.0;

/// What these signs say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KitSigns {
    /// Both guns with their parts, and which is in the hands, and the rounds in each.
    pub guns: [Option<(u8, Parts)>; 2],
    pub rounds: [Option<u32>; 2],
    pub hand: usize,
    /// What the sight in the hands magnifies.
    pub power: Option<u32>,
    /// There is a lamp on the gun in the hands: whether it is on.
    pub lamp: Option<bool>,
    /// What lies at the feet, if it is a gun or a part.
    pub found: Option<Find>,
    /// For what it is made, or for which gun the rounds are that lie there, with `parts_fit` (fitting.rs).
    pub make: Option<u8>,
}

/// A gun as two numbers without a nought at their beginning: which it is and its sight; muzzle, grip, magazine and rail.
fn numbers(gun: u8, parts: Parts) -> [u32; 2] {
    let p = parts.0.map(|k| u32::from(k) + 1);
    [(u32::from(gun) + 1) * 10 + p[SIGHT], p[MUZZLE] * 1000 + p[GRIP] * 100 + p[MAGAZINE] * 10 + p[RAIL]]
}

fn gun_of(first: u32, rest: u32) -> Option<(u8, Parts)> {
    let mut parts = [first % 10, rest / 1000, rest / 100 % 10, rest / 10 % 10, rest % 10];
    if !(1..=4).contains(&(first / 10)) || (0..SLOTS).any(|k| parts[k] == 0 || parts[k] > u32::from(super::kit::KINDS[k]) + 1) || rest > 9999 {
        return None;
    }
    parts.iter_mut().for_each(|p| *p -= 1);
    Some(((first / 10 - 1) as u8, Parts(parts.map(|p| p as u8))))
}

/// A magazine stands close behind another number: only its last two figures are its own.
fn magazine(frame: &GameFrame, right: usize, top: usize) -> Option<u32> {
    read_number(frame, (right, top, DOT_PX), INK).map(|n| n % 100)
}

fn close_to(p: [u8; 3], c: [f32; 3], by: f32) -> bool {
    p.iter().zip(c).all(|(p, c)| (f32::from(*p) - c).abs() <= by)
}

pub fn read(frame: &GameFrame) -> KitSigns {
    let row = |k: usize| gun_of(read_number(frame, (FIRST, TOPS[k], DOT_PX), INK)?, read_number(frame, (REST, TOPS[k], DOT_PX), INK)?);
    let guns = [row(0), row(1)];
    let mark = |k: usize| f32::from(frame.pixel(PLATE_AT.0 as u32 + 4, TOPS[k] as u32 + 7)[1]);
    let lamp = frame.pixel(LAMP_AT.0 as u32 + 6, LAMP_AT.1 as u32 + 6);
    // Without a plate all of this is a pattern on the ground.
    let plate = [(1, 1), (PLATE_AT.2 - 2, PLATE_AT.3 - 2), (1, PLATE_AT.3 - 2)].iter().all(|(a, b)| close_to(frame.pixel((PLATE_AT.0 + a) as u32, (PLATE_AT.1 + b) as u32), PLATE, 34.0));
    let found = || {
        let first = read_number(frame, (FOUND_AT.0 + 30, FOUND_AT.1 + 5, DOT_PX), INK)?;
        if first >= 50 {
            let (slot, kind) = ((first / 10 - 5) as usize, (first % 10) as u8);
            return (slot < SLOTS && kind > 0 && kind <= super::kit::KINDS[slot]).then_some(Find::Part { slot: slot as u8, kind }).or(super::wear::of_code(first).map(Find::Wear)).or(super::drone_signs::of_code(first));
        }
        let (gun, parts) = gun_of(first, read_number(frame, (FOUND_AT.0 + 84, FOUND_AT.1 + 5, DOT_PX), INK)?)?;
        Some(Find::Gun(Piece { gun, mag: magazine(frame, FOUND_AT.0 + 114, FOUND_AT.1 + 5)?, parts }))
    };
    let found = found();
    // Beside a gun nothing of the kind stands: its number says it.
    let figure = |left: usize, most: u32| {
        let framed = [(1, 1), (MAKE_AT.2 - 2, 1), (1, MAKE_AT.3 - 2), (MAKE_AT.2 - 2, MAKE_AT.3 - 2)].iter().all(|(a, b)| close_to(frame.pixel((left + a) as u32, (MAKE_AT.1 + b) as u32), PLATE, 34.0));
        framed.then(|| read_number(frame, (left + MAKE_END.0 - MAKE_AT.0, MAKE_END.1, MAKE_END.2), INK)).flatten().filter(|n| (1..=most).contains(n)).map(|n| n as u8 - 1)
    };
    let make = match found { Some(Find::Gun(_)) => None, Some(_) => figure(MAKE_AT.0, 5), None => figure(ROUNDS_MAKE_LEFT, 4) };
    if !plate {
        return KitSigns { found, make, ..KitSigns::default() };
    }
    KitSigns {
        guns,
        rounds: [0, 1].map(|k| guns[k].and_then(|_| magazine(frame, ROUNDS, TOPS[k]))),
        hand: usize::from(mark(1) > mark(0)),
        power: read_number(frame, POWER_AT, INK).filter(|n| (1..=6).contains(n)),
        lamp: if close_to(lamp, LAMP_ON, 70.0) && lamp[0] > lamp[2].saturating_add(50) { Some(true) } else if close_to(lamp, LAMP_OFF, 40.0) { Some(false) } else { None },
        found,
        make,
    }
}

/// A small drawing of a part for the sign: `u` to the right of its middle and `h` up, in metres of a picture 0.86 m wide.
fn icon(slot: usize, kind: u8, u: f32, h: f32) -> Option<[f32; 3]> {
    let (dark, glass, light) = ([26.0, 27.0, 30.0], [96.0, 140.0, 190.0], [255.0, 226.0, 130.0]);
    let within = |a: f32, b: f32, c: f32, d: f32| u >= a && u < b && h >= c && h < d;
    let ring = |x: f32, y: f32, r: f32| (u - x).hypot(h - y) < r;
    let bar = |c: [f32; 3], on: bool| on.then_some(c);
    match (slot, kind) {
        (SIGHT, DOT) => bar([230.0, 40.0, 30.0], ring(0.0, 0.24, 0.035)).or(bar(glass, ring(0.0, 0.24, 0.11))).or(bar(dark, ring(0.0, 0.24, 0.15) || within(-0.1, 0.1, 0.04, 0.12))),
        (SIGHT, HOLO) => bar([230.0, 40.0, 30.0], ring(0.0, 0.24, 0.03)).or(bar(glass, within(-0.13, 0.13, 0.14, 0.34))).or(bar(dark, within(-0.18, 0.18, 0.04, 0.39))),
        (SIGHT, _) => {
            // The higher the power the longer the tube.
            let long = 0.10 + 0.045 * f32::from(kind);
            bar(glass, within(long - 0.04, long, 0.1, 0.32)).or(bar(dark, within(-long, long, 0.15, 0.27) || within(long - 0.1, long, 0.08, 0.34) || within(-long, 0.05 - long, 0.12, 0.3)))
        }
        (MUZZLE, k) => {
            let long = [0.0, 0.16, 0.13, 0.36][k as usize % 4];
            let slits = k == 1 && ((u + 0.4).rem_euclid(0.1) < 0.035) && within(-0.12, 0.13, 0.17, 0.30) || k == 2 && u > 0.0 && (h - 0.2).abs() < 0.02;
            bar(WHITE, slits).or(bar(dark, within(-long, long, 0.11, 0.30) || within(-long - 0.08, long, 0.17, 0.24)))
        }
        (GRIP, k) => bar(dark, within(-0.24, 0.24, 0.30, 0.37) || match k { 1 => within(-0.06, 0.06, 0.0, 0.32), 2 => h > 0.06 && (u - (0.32 - h) * 0.9 + 0.1).abs() < 0.07 && h < 0.32, _ => within(-0.05, 0.05, 0.14, 0.32) || ring(0.0, 0.14, 0.06) }),
        (MAGAZINE, k) => bar([214.0, 90.0, 60.0], k == 2 && within(-0.08, 0.1, 0.02, 0.09)).or(bar(dark, h >= if k == 1 { 0.0 } else { 0.12 } && h < 0.4 && (u - 0.25 * (0.2 - h).powi(2)).abs() < 0.075 || k == 2 && within(-0.08, 0.1, 0.0, 0.14))),
        (RAIL, 1) => bar(light, u > 0.1 && u < 0.4 && (h - 0.2).abs() < 0.03 + 0.4 * (u - 0.1)).or(bar(dark, within(-0.2, 0.1, 0.13, 0.27))),
        (RAIL, _) => bar([230.0, 30.0, 24.0], within(0.08, 0.42, 0.185, 0.215)).or(bar(dark, within(-0.2, 0.08, 0.12, 0.28))),
        _ => None,
    }
}

/// How large the lens of a sight is, as a part of the height of the picture.
fn lens(kind: u8) -> f32 {
    match kind { TWO => 0.36, THREE => 0.32, _ => super::real::LENS }
}

impl Battle {
    /// What the player's sight magnifies and how large its lens is. By the older rules there is one scope.
    pub(super) fn scope_view(&self) -> (f32, f32) {
        let kit = &self.player().kit;
        if kit.parts.0[SIGHT] == 0 { (super::real::SCOPE_TIMES, super::real::LENS) } else { (kit.times(), lens(kit.parts.0[SIGHT])) }
    }

    /// The lines in the lens of a scope, at a place so far from its middle.
    pub(super) fn reticle(&self, x: i32, y: i32, r: f32) -> Option<[u8; 3]> {
        let (dark, red) = ([22, 22, 24], [226, 40, 30]);
        let (ax, ay) = (x.abs(), y.abs());
        match self.player().kit.parts.0[SIGHT] {
            // A red point with a thin ring.
            TWO => if x * x + y * y <= 5 { Some(red) } else { ((x as f32).hypot(y as f32) - 26.0).abs().lt(&0.8).then_some(dark) },
            // An arrow head, and marks for farther away under it.
            THREE => if (0..12).contains(&y) && (ax - y * 3 / 4).abs() <= 1 { Some(red) } else { (x == 0 && y > 16 || y > 16 && y % 14 == 0 && ax < 9 - y / 14).then_some(dark) },
            // A fine cross with marks, and thick towards its ends.
            SIX => (x == 0 || y == 0 || ax < 4 && ay % 16 == 0 && ay < 100 || ay < 4 && ax % 16 == 0 && ax < 100 || (ax < 3 || ay < 3) && (ax.max(ay) as f32) > r * 0.62).then_some(dark),
            _ => (x == 0 || y == 0).then_some(dark),
        }
    }
}

impl View<'_> {
    /// What stands about the middle of the picture when he looks through a sight that magnifies nothing.
    pub(super) fn open_sight(&mut self) {
        let game = self.game;
        let kit = game.player().kit;
        if !game.config.parts || !game.aiming || game.player().scope || game.player().blind > 0 {
            return;
        }
        // It comes up from below.
        let late = game.player().sights_up().saturating_sub(game.aims_for) as i32 * 26;
        let (dark, side) = ([24.0, 25.0, 28.0], [44.0, 45.0, 48.0]);
        for y in H / 2 - 110..H - 60 {
            for x in W / 2 - 130..W / 2 + 130 {
                let (u, v) = (x as i32 - (W / 2) as i32, y as i32 - (H / 2) as i32 - late);
                let r = (u as f32).hypot(v as f32);
                let c = match kit.parts.0[SIGHT] {
                    DOT => if r < 3.2 && late == 0 { Some([236.0, 30.0, 24.0]) } else if (72.0..84.0).contains(&r) { Some(dark) } else if u.abs() < 46 && (78..122).contains(&v) { Some(side) } else { None },
                    HOLO => {
                        let ring = (r - 30.0).abs() < 1.4 || r < 2.6 || (r - 34.0).abs() < 5.0 && (u.abs() < 2 || v.abs() < 2);
                        let (inside, about) = (u.abs() < 84 && (-60..62).contains(&v), u.abs() < 97 && (-72..104).contains(&v));
                        if ring && late == 0 { Some([236.0, 40.0, 30.0]) } else if about && !inside { Some(dark) } else { None }
                    }
                    // A post between two ears, and the notch before the eye, out of focus.
                    _ => if u.abs() < 4 && (0..70).contains(&v) || (r - 34.0).abs() < 3.0 && v > -20 { Some(dark) } else if (64..112).contains(&v) && u.abs() < 74 && !(u.abs() < 13 && v < 84) { Some(side) } else { None },
                };
                if let Some(c) = c.filter(|_| y < H - 60) {
                    self.fill(x, y, 1, 1, c);
                }
            }
        }
    }

    pub(super) fn kit_signs(&mut self) {
        let game = self.game;
        if !game.has_kits() {
            return;
        }
        let me = game.player();
        if let Some(p) = me.piece() {
            let (left, top, wide, high) = PLATE_AT;
            self.fill(left, top, wide, high, PLATE);
            let rows = if me.kit.second { [me.kit.other, Some(p)] } else { [Some(p), me.kit.other] };
            for (k, p) in rows.into_iter().enumerate() {
                let Some(p) = p else { continue };
                let [first, rest] = numbers(p.gun, p.parts);
                self.number(FIRST, TOPS[k], first, DOT_PX, WHITE);
                self.number(REST, TOPS[k], rest, DOT_PX, WHITE);
                self.number(ROUNDS, TOPS[k], p.mag, DOT_PX, WHITE);
            }
            self.fill(left + 2, TOPS[usize::from(me.kit.second)], 4, 15, WHITE);
            if me.scope {
                self.number(POWER_AT.0, POWER_AT.1, me.kit.times().floor() as u32, POWER_AT.2, WHITE);
            }
            if game.config.lamps && me.kit.has_lamp() {
                self.fill(LAMP_AT.0, LAMP_AT.1, 12, 13, if me.kit.lamp_on { LAMP_ON } else { LAMP_OFF });
            }
        }
        self.wear_signs();
        self.pack_signs();
        // Not over the open map, whose white ring it would look like.
        // In a raid the key takes what goes into the bag first.
        // On the island rounds keep the mark that says for which gun they are: they weigh, and for another gun they are of no use.
        let bagged = game.ware_at_his_feet().is_some_and(|w| w.room && (game.in_works() || !matches!(w.stow, super::raid::Stow::Loot(_))));
        let shown = game.nearest_find().filter(|_| !bagged && !game.map_open && game.aloft().is_none());
        if let Some(make) = shown.and_then(|(near, _)| game.make_of(near)) {
            let rounds = matches!(shown, Some((_, None)));
            let left = if rounds { ROUNDS_MAKE_LEFT } else { MAKE_AT.0 };
            self.fill(left, MAKE_AT.1, MAKE_AT.2, MAKE_AT.3, PLATE);
            self.number(left + MAKE_END.0 - MAKE_AT.0, MAKE_END.1, u32::from(make) + 1, MAKE_END.2, WHITE);
            if rounds {
                // On a light ground as parts are, and beside the box one of the rounds that are in it, as long and as thick as it is beside the others.
                self.fill(PICK_AT.0 + 32, PICK_AT.1, 52, 26, [196.0, 198.0, 200.0]);
                let (case, whole, thick) = [(13, 17, 3), (11, 16, 4), (7, 10, 5), (16, 22, 4)][make as usize % 4];
                let (x, foot) = (PICK_AT.0 + 72, PICK_AT.1 + 24);
                self.fill(x, foot - whole, thick.max(3) - 2, whole - case, [176.0, 96.0, 58.0]);
                self.fill(x - 1, foot - case, thick, case, [190.0, 140.0, 40.0]);
            }
        }
        if let Some((_, Some(found))) = shown {
            let (left, top) = FOUND_AT;
            self.fill(left, top, if matches!(found, Find::Gun(_)) { 116 } else { 34 }, 26, PLATE);
            match found {
                Find::Gun(p) => {
                    let [first, rest] = numbers(p.gun, p.parts);
                    self.number(left + 30, top + 5, first, DOT_PX, WHITE);
                    self.number(left + 84, top + 5, rest, DOT_PX, WHITE);
                    self.number(left + 114, top + 5, p.mag, DOT_PX, WHITE);
                }
                Find::Part { slot, kind } => self.number(left + 30, top + 5, (u32::from(slot) + 5) * 10 + u32::from(kind), DOT_PX, WHITE),
                Find::Wear(item) => self.number(left + 30, top + 5, super::wear::code(item), DOT_PX, WHITE),
                Find::Drone { .. } | Find::Wire => self.number(left + 30, top + 5, super::drone_signs::code(&found), DOT_PX, WHITE),
            }
        }
    }

    fn draws(&mut self, icon: &dyn Fn(f32, f32) -> Option<[f32; 3]>) {
        for (x, y) in (0..26).flat_map(|y| (0..52).map(move |x| (x, y))) {
            if let Some(c) = icon((x as f32 - 25.5) / 60.0, (25.5 - y as f32) / 60.0) {
                self.fill(PICK_AT.0 + 32 + x, PICK_AT.1 + y, 1, 1, c);
            }
        }
    }

    /// The sign that something of ours lies at the feet: the letter as ever, and what it is.
    pub(super) fn finds_sign(&mut self, what: &Find) {
        let white = WHITE;
        self.fill(PICK_AT.0, PICK_AT.1, 26, 26, white);
        for (a, b, c, d) in [(8, 5, 3, 16), (8, 5, 11, 3), (8, 12, 8, 3)] {
            self.fill(PICK_AT.0 + a, PICK_AT.1 + b, c, d, [20.0; 3]);
        }
        match what {
            Find::Gun(_) => {
                for (a, b, c, d) in [(2, 9, 46, 5), (2, 9, 12, 10), (18, 13, 5, 10), (26, 13, 6, 12), (48, 10, 4, 2)] {
                    self.fill(PICK_AT.0 + 32 + a, PICK_AT.1 + b, c, d, [40.0, 40.0, 44.0]);
                }
            }
            Find::Part { slot, kind } => {
                // On a light ground, or nobody would see a black part before dark earth.
                self.fill(PICK_AT.0 + 32, PICK_AT.1, 52, 26, [196.0, 198.0, 200.0]);
                self.draws(&|u, h| icon(*slot as usize, *kind, u, h));
            }
            Find::Wear(item) => {
                self.fill(PICK_AT.0 + 32, PICK_AT.1, 52, 26, [196.0, 198.0, 200.0]);
                self.draws(&|u, h| super::wear::icon(*item, u, h));
            }
            Find::Drone { .. } | Find::Wire => {
                self.fill(PICK_AT.0 + 32, PICK_AT.1, 52, 26, [196.0, 198.0, 200.0]);
                self.draws(&|u, h| super::drone_signs::icon(what, u, h));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::kit::{Lying, KINDS, LAMP};
    use super::super::player::read_signs;
    use super::super::video::streamed;
    use super::super::BattleConfig;
    use super::*;

    fn island(seed: u64) -> Battle {
        let mut b = Battle::new(seed, BattleConfig { size_m: 400.0, bots: 3, like: false, two_guns: true, parts: true, lamps: true, ..BattleConfig::official_close() });
        b.config.like = true;
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare) = (true, 27, 64);
        b
    }

    #[test]
    fn what_the_signs_say_is_read_clean_and_through_a_stream() {
        let (mut wrong, mut all) = (0, 0);
        for seed in 0..36u64 {
            let mut b = island(985_300 + seed);
            let k = |n: u64, of: u8| ((seed * 7 + n * 5) % u64::from(of + 1)) as u8;
            let parts = |n: u64| Parts(std::array::from_fn(|s| k(n + s as u64, KINDS[s])));
            let me = &mut b.fighters[0];
            me.kit.other = (seed % 4 > 0).then(|| Piece { gun: (seed / 4 % 4) as u8, mag: (seed * 11 % 41) as u32, parts: parts(3) });
            me.takes_in_hand(Piece { gun: (seed % 4) as u8, mag: 27, parts: parts(1) });
            (me.kit.second, me.kit.lamp_on) = (seed % 3 == 0, seed % 2 == 0);
            let at = [me.x, me.y, me.z];
            let what = if seed % 3 == 0 { Find::Gun(Piece { gun: (seed / 3 % 4) as u8, mag: (seed * 7 % 41) as u32, parts: parts(5) }) } else { let s = (seed % 5) as usize; Find::Part { slot: s as u8, kind: 1 + (seed / 5) as u8 % KINDS[s] } };
            // Whatever is of use to him would come before it.
            b.loot.clear();
            b.lying = vec![Lying { what, at, taken: false }];
            let me = b.player();
            let (hand, other) = (me.piece().map(|p| (p.gun, p.parts)), me.kit.other.map(|p| (p.gun, p.parts)));
            let (loaded, behind) = (me.piece().map(|p| p.mag), me.kit.other.map(|p| p.mag));
            let there = KitSigns {
                guns: if me.kit.second { [other, hand] } else { [hand, other] },
                rounds: if me.kit.second { [behind, loaded] } else { [loaded, behind] },
                hand: usize::from(me.kit.second),
                power: me.scope.then(|| me.kit.times() as u32),
                lamp: (me.kit.parts.0[RAIL] == LAMP).then_some(me.kit.lamp_on),
                found: Some(what),
                make: None,
            };
            let clear = b.frame();
            assert_eq!(read(&clear), there, "seed {seed}");
            all += 1;
            let said = read(&streamed(&clear, 10.0));
            if said != there {
                wrong += 1;
                println!("seed {seed}: {said:?} and not {there:?}");
            }
            assert!(read_signs(&clear).can_pick);
        }
        assert!(wrong * 20 <= all, "{wrong} of {all} read wrong through a stream");
    }

    #[test]
    fn what_was_read_before_is_read_the_same() {
        for seed in 0..12u64 {
            for map in [false, true] {
                let mut b = island(985_400 + seed);
                b.lying.clear();
                b.map_open = map;
                b.fighters[0].kit.other = Some(Piece { gun: 2, mag: 3, parts: Parts([4, 1, 2, 1, 2]) });
                let with = b.frame();
                (b.config.two_guns, b.config.parts, b.config.lamps) = (false, false, false);
                let without = b.frame();
                assert_eq!(read_signs(&with), read_signs(&without));
                assert_eq!(read_signs(&streamed(&with, 10.0)), read_signs(&streamed(&without, 10.0)));
                let h = b.player().yaw;
                assert_eq!(super::super::player::read_map(&with, h), super::super::player::read_map(&without, h));
                // Not a point beside the plate has changed.
                let (x0, y0, w, h) = PLATE_AT;
                let other = (0..W * H).filter(|i| with.rgb[i * 3..i * 3 + 3] != without.rgb[i * 3..i * 3 + 3]).filter(|i| !((x0..x0 + w).contains(&(i % W)) && (y0..y0 + h).contains(&(i / W)))).count();
                assert_eq!(other, 0);
            }
        }
    }

    #[test]
    fn nobody_reads_guns_off_the_ground() {
        for seed in 0..12u64 {
            let mut b = island(985_500 + seed);
            (b.fighters[0].armed, b.lying) = (false, Vec::new());
            b.loot.clear();
            assert_eq!(read(&b.frame()), KitSigns::default());
        }
    }

    #[test]
    fn every_part_has_a_drawing_of_its_own() {
        let mut seen = std::collections::HashSet::new();
        for (slot, kinds) in KINDS.iter().enumerate() {
            for kind in 1..=*kinds {
                let drawn: Vec<bool> = (0..52 * 26).map(|i| icon(slot, kind, ((i % 52) as f32 - 25.5) / 60.0, (25.5 - (i / 52) as f32) / 60.0).is_some()).collect();
                assert!(drawn.iter().filter(|d| **d).count() > 60 && seen.insert(drawn), "slot {slot} kind {kind}");
            }
        }
    }
}
