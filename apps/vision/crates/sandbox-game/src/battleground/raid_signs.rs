//! What the screen says in a raid, and how that is read off the picture: what is in the bag and what it weighs, what lies at his feet and whether it goes in,
//! what can be searched, how far the search and the way out have come, the open bag, and the plan of the works on the map. The time that is left stands where
//! the clock of the zone does, and is read as that is.

use super::bag::{ACROSS, DOWN, EASY_KG};
use super::foundry::{ABOVE, BARRED, GATE, GROUND};
use super::raid::{AtFeet, Stow, LEAVES};
use super::view::{read_number, View, DOOR_AT, FRAME_H, FRAME_W, PICK_AT, SPARE_AT};
use super::wares::{of, WARES};
use super::world::{Battle, Solid};
use crate::render::GameFrame;

const W: usize = FRAME_W as usize;
const H: usize = FRAME_H as usize;
type C = [f32; 3];
const DARK: C = [30.0; 3];
const WHITE: C = [240.0; 3];
const INK: [u8; 3] = [240; 3];
/// The small weight beside the kilograms, while they slow nobody down and when they do.
const LIGHT: C = [150.0, 160.0, 170.0];
const HEAVY: C = [246.0, 130.0, 50.0];
const DULL: C = [128.0; 3];
const DOT: usize = 3;

/// How many metres of the works the small map shows from side to side.
pub const MAP_M: f32 = 72.0;
/// Upper left: three rows, each a small mark and a number: worth, kilograms with what is worn, cells that are free.
const PLATE: (usize, usize, usize, usize) = (12, 12, 96, 66);
const ROWS: [usize; 3] = [PLATE.1 + 5, PLATE.1 + 25, PLATE.1 + 45];
const RIGHT: usize = PLATE.0 + 86;
/// How far the search or the way out is: left, top, width, height.
const BAR: (usize, usize, usize, usize) = (W / 2 - 100, 200, 200, 10);
const SEARCHES: C = [240.0, 190.0, 80.0];
const LEAVES_INK: C = [70.0, 214.0, 110.0];
/// The sign that something can be searched.
const SEARCH_AT: (usize, usize) = (W / 2 + 40, H / 2 + 160);
/// Under the sign for what lies at his feet: which thing it is, its worth, its cells and its weight.
const THING: (usize, usize, usize, usize) = (PICK_AT.0, PICK_AT.1 + 30, 140, 22);
const THING_RIGHTS: [usize; 4] = [THING.0 + 28, THING.0 + 74, THING.0 + 104, THING.0 + 134];
/// The open bag, and the side of a cell.
const BAG: (usize, usize) = (24, 104);
const CELL: usize = 36;
const FRAME: C = [222.0, 150.0, 70.0];
const EMPTY: C = [56.0, 58.0, 62.0];
/// Added to the number of a thing, so that it always has two figures.
const FIRST: u32 = 10;
/// Beside the sign for a door: a padlock, red without the key and green with it. And under the bar: the key that this gate wants.
const LOCK_AT: (usize, usize) = (DOOR_AT.0 + 64, DOOR_AT.1);
const ASKS: (usize, usize, usize, usize) = (W / 2 - 30, 218, 60, 23);
/// Upper right, under the record: a row for every way out. An arrow that turns with his head, its tip green where he can go out and red where a key is wanted that he has
/// not; how many metres; a bar above or below where it is on another storey; and the key. (The user's wish, 2027-01-02.)
const EXITS: (usize, usize, usize) = (W - 146, 86, 138);
const EXIT_ROW: usize = 24;
const MOST_EXITS: usize = 5;
/// Beside the bar, while he goes out: the seconds that are left.
const SECONDS: (usize, usize, usize, usize) = (W / 2 + 110, 192, 42, 27);
/// Right of the rounds: two figures, the kind in the gun and the next.
const KINDS_AT: (usize, usize, usize, usize) = (SPARE_AT.0 + 14, SPARE_AT.1 - 8, 40, 28);
/// Left of the middle, under the open bag: a row for each part of the body from the head down, one for food, one for drink and one for pain.
const BODY: (usize, usize, usize, usize) = (12, 336, 92, 144);
const ROW: usize = 14;
const LONG: usize = 44;
const FOOD: C = [226.0, 160.0, 70.0];
const DRINK: C = [90.0, 164.0, 232.0];
const BLOOD: [C; 2] = [[232.0, 130.0, 120.0], [220.0, 36.0, 36.0]];
const BROKEN: C = [236.0, 206.0, 60.0];
const PAIN: C = [190.0, 96.0, 226.0];
const STILLED: C = [96.0, 206.0, 170.0];
const CURES: C = [96.0, 170.0, 240.0];
const OPENS: C = [60.0, 190.0, 100.0];
const BARS: C = [220.0, 70.0, 56.0];

/// What lies at his feet, as the sign says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thing {
    pub ware: u8,
    pub worth: u32,
    pub cells: [u8; 2],
    pub kg: u32,
    /// It goes into the bag.
    pub room: bool,
}

/// A thing in the open bag: where its upper left cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packed {
    pub ware: u8,
    pub at: [u8; 2],
    pub turned: bool,
    pub chosen: bool,
}

/// One part of the body as its row says it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PartSign {
    /// 0 to 1, to about a fiftieth.
    pub left: f32,
    pub bleeds: u8,
    pub broken: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodySigns {
    pub parts: [PartSign; 7],
    pub hurts: bool,
    pub stilled: bool,
    /// Food and drink, 0 to 1.
    pub meters: [f32; 2],
}

/// A way out as its row says it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExitSign {
    /// Where it is from where he looks, to the right, and how far.
    pub bearing: f32,
    pub metres: u32,
    /// Nothing but the way keeps him from it.
    pub open: bool,
    /// On a storey above (1) or below (-1).
    pub storey: i8,
    pub key: Option<u8>,
}

/// What these signs say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaidSigns {
    pub worth: Option<u32>,
    pub kg: Option<u32>,
    /// What he carries slows him.
    pub slowed: bool,
    pub free: Option<u32>,
    pub searching: Option<f32>,
    pub leaving: Option<f32>,
    /// Seconds until he is out, and the ways out.
    pub seconds: Option<u32>,
    pub exits: Vec<ExitSign>,
    pub can_search: bool,
    /// The door before him is locked, and whether he has the key; and the key that the gate he stands in wants.
    pub locked: Option<bool>,
    pub asks: Option<u8>,
    /// The kind of rounds in the gun and that of the next magazine (rounds.rs).
    pub rounds: Option<[u8; 2]>,
    /// The seven parts of his body, whether it hurts and whether something stills that, food and drink, and how far what he does about it has come.
    pub body: Option<BodySigns>,
    pub treating: Option<f32>,
    pub thing: Option<Thing>,
    pub bag: Option<Vec<Packed>>,
}

fn near(p: [u8; 3], c: C, by: f32) -> bool {
    p.iter().zip(c).all(|(p, c)| (f32::from(*p) - c).abs() <= by)
}

/// A dark plate of these signs stands there.
fn plate(frame: &GameFrame, at: (usize, usize, usize, usize)) -> bool {
    super::bodycam_eyes::written_on(frame, at)
}

/// The open bag lies over the picture.
fn bag_is_open(frame: &GameFrame) -> bool {
    let (wide, high) = (CELL * usize::from(ACROSS), CELL * usize::from(DOWN));
    let rim = (0..12).flat_map(|k| { let (a, b) = ((2 * k + 1) * wide / 24, (2 * k + 1) * high / 24); [(BAG.0 + a, BAG.1 - 3), (BAG.0 + a, BAG.1 + high + 2), (BAG.0 - 3, BAG.1 + b), (BAG.0 + wide + 2, BAG.1 + b)] });
    rim.filter(|(a, b)| near(frame.pixel(*a as u32, *b as u32), FRAME, 50.0)).count() >= 40
}

/// Where these signs stand in this picture: left, top, width, height. Who bends a picture leaves them as they are (bodycam_eyes.rs).
pub(super) fn places(frame: &GameFrame) -> Vec<[usize; 4]> {
    let (x, y, w, h) = BAR;
    let plates = [PLATE, (x - 4, y - 4, w + 8, h + 8), ASKS, BODY, KINDS_AT, THING];
    let mut all: Vec<[usize; 4]> = plates.into_iter().filter(|p| plate(frame, *p)).map(|(x, y, w, h)| [x, y, w, h]).collect();
    if plate(frame, THING) {
        // The dull square says that there is no room for it.
        all.push([PICK_AT.0, PICK_AT.1, 58, 26]);
    }
    if plate(frame, SECONDS) {
        all.push([SECONDS.0, SECONDS.1, SECONDS.2, SECONDS.3]);
    }
    let n = exits(frame).len();
    if n > 0 {
        all.push([EXITS.0, EXITS.1, EXITS.2, 4 + n * EXIT_ROW]);
    }
    if says(frame, SEARCH_AT) {
        all.push([SEARCH_AT.0, SEARCH_AT.1, 58, 26]);
    }
    if bag_is_open(frame) {
        all.push([BAG.0 - 5, BAG.1 - 5, CELL * usize::from(ACROSS) + 10, CELL * usize::from(DOWN) + 36]);
    }
    all
}

/// The rows of the ways out, as many as there are.
fn exits(frame: &GameFrame) -> Vec<ExitSign> {
    let at = |x: usize, y: usize| frame.pixel(x as u32, y as u32);
    let row = |k: usize| -> Option<ExitSign> {
        let (x, y) = (EXITS.0, EXITS.1 + 2 + k * EXIT_ROW);
        if ![(2, 1), (2, EXIT_ROW - 2), (EXITS.2 - 2, 1), (EXITS.2 - 2, EXIT_ROW - 2)].iter().all(|(a, b)| near(at(x + a, y + b), DARK, 40.0)) {
            return None;
        }
        let metres = read_number(frame, (x + 78, y + 4, DOT), INK)?;
        // The tip of the arrow about the middle of its field.
        let tip = |c: C| { let all: Vec<(f32, f32)> = (0..22).flat_map(|b| (0..26).map(move |a| (a, b))).filter(|(a, b)| near(at(x + 2 + a, y + 1 + b), c, 60.0)).map(|(a, b)| (a as f32 - 12.5, b as f32 - 10.5)).collect(); all };
        let (green, red) = (tip(OPENS), tip(BARS));
        let open = green.len() > red.len();
        let all = if open { green } else { red };
        if all.len() < 6 {
            return None;
        }
        let (a, b) = all.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
        let bar = |b: usize| near(at(x + 88, y + b), SEARCHES, 60.0);
        let key = read_number(frame, (x + 132, y + 4, DOT), INK).and_then(|n| n.checked_sub(FIRST)).filter(|w| (*w as usize) < WARES.len()).map(|w| w as u8);
        Some(ExitSign { bearing: a.atan2(-b), metres, open, storey: if bar(5) { 1 } else if bar(18) { -1 } else { 0 }, key })
    };
    (0..MOST_EXITS).map_while(row).collect()
}

pub fn read(frame: &GameFrame) -> RaidSigns {
    let at = |x: usize, y: usize| frame.pixel(x as u32, y as u32);
    let mut s = RaidSigns { exits: exits(frame), ..RaidSigns::default() };
    let plate = |p: (usize, usize, usize, usize)| plate(frame, p);
    if plate(PLATE) {
        let row = |k: usize, ink| read_number(frame, (RIGHT, ROWS[k], DOT), ink);
        s.worth = row(0, INK);
        s.kg = row(1, INK);
        s.slowed = near(at(PLATE.0 + 13, PLATE.1 + 36), HEAVY, 60.0);
        s.free = row(2, INK);
    }
    let (x, y, w, h) = BAR;
    if plate((x - 4, y - 4, w + 8, h + 8)) {
        let full = |c: C| (0..w).take_while(|a| near(at(x + a, y + h / 2), c, 60.0)).count() as f32 / w as f32;
        let (seeks, goes, cures) = (full(SEARCHES), full(LEAVES_INK), full(CURES));
        s.treating = (cures > 0.0).then_some(cures);
        (s.searching, s.leaving) = ((seeks > 0.0).then_some(seeks), (goes > 0.0).then_some(goes));
    }
    if s.leaving.is_some() && plate(SECONDS) {
        s.seconds = read_number(frame, (SECONDS.0 + 38, SECONDS.1 + 4, 4), [70, 214, 110]);
    }
    s.can_search = says(frame, SEARCH_AT) && near(at(SEARCH_AT.0 + 45, SEARCH_AT.1 + 18), SEARCHES, 60.0);
    let (x, y) = LOCK_AT;
    if near(at(x + 13, y + 17), DARK, 40.0) && near(at(x + 2, y + 2), WHITE, 40.0) {
        s.locked = [(OPENS, true), (BARS, false)].into_iter().find(|(c, _)| near(at(x + 7, y + 17), *c, 60.0)).map(|l| l.1);
    }
    if plate(ASKS) && near(at(ASKS.0 + 8, ASKS.1 + 15), BARS, 60.0) {
        s.asks = read_number(frame, (ASKS.0 + 52, ASKS.1 + 4, DOT), INK).and_then(|n| n.checked_sub(FIRST)).filter(|w| (*w as usize) < WARES.len()).map(|w| w as u8);
    }
    if plate(BODY) {
        let row = |k: usize| (BODY.0 + 24, BODY.1 + 5 + k * ROW);
        let bar = |k: usize, lit: &dyn Fn([u8; 3]) -> bool| { let (x, y) = row(k); (0..LONG).take_while(|a| lit(at(x + a, y + 4))).count() as f32 / LONG as f32 };
        let light = |p: [u8; 3]| p[0] > 140;
        let mut body = BodySigns { meters: [bar(7, &|p| near(p, FOOD, 70.0)), bar(8, &|p| near(p, DRINK, 70.0))], ..BodySigns::default() };
        for (k, part) in body.parts.iter_mut().enumerate() {
            let (x, y) = row(k);
            let (blood, breaks) = (at(x + LONG + 8, y + 4), at(x + LONG + 18, y + 4));
            let bleeds = if near(blood, BLOOD[1], 60.0) { 2 } else { u8::from(near(blood, BLOOD[0], 60.0)) };
            *part = PartSign { left: bar(k, &light), bleeds, broken: near(breaks, BROKEN, 70.0) };
        }
        let (x, y) = row(9);
        (body.hurts, body.stilled) = (near(at(x + 6, y + 4), PAIN, 70.0), near(at(x + 26, y + 4), STILLED, 70.0));
        s.body = Some(body);
    }
    if plate(KINDS_AT) {
        let kind = |right: usize| read_number(frame, (KINDS_AT.0 + right, KINDS_AT.1 + 6, DOT), INK).filter(|n| (1..=super::rounds::KINDS as u32).contains(n)).map(|n| n as u8 - 1);
        s.rounds = kind(18).zip(kind(36)).map(|(a, b)| [a, b]);
    }
    if plate(THING) {
        let n = THING_RIGHTS.map(|right| read_number(frame, (right, THING.1 + 4, DOT), INK));
        if let [Some(ware), Some(worth), Some(cells), Some(kg)] = n {
            s.thing = (ware >= FIRST && ware < FIRST + WARES.len() as u32).then(|| Thing { ware: (ware - FIRST) as u8, worth, cells: [(cells / 10) as u8, (cells % 10) as u8], kg, room: says(frame, PICK_AT) });
        }
    }
    if bag_is_open(frame) {
        let cells = (0..DOWN).flat_map(|y| (0..ACROSS).map(move |x| [x, y]));
        s.bag = Some(cells.filter_map(|c| {
            let (x, y) = corner(c);
            let n = read_number(frame, (x + 30, y + 7, DOT), INK)?;
            let turned = near(at(x + 27, y + 27), WHITE, 60.0);
            let ware = n.checked_sub(FIRST).filter(|w| (*w as usize) < WARES.len())?;
            // The frame about it, left and above.
            let chosen = [(2, 12), (2, 20), (10, 2), (20, 2)].iter().all(|(a, b)| near(at(x + a, y + b), WHITE, 60.0));
            Some(Packed { ware: ware as u8, at: c, turned, chosen })
        }).collect());
    }
    s
}

/// The letter of the key on its white square, as every sign has it.
fn says(frame: &GameFrame, at: (usize, usize)) -> bool {
    near(frame.pixel(at.0 as u32 + 3, at.1 as u32 + 22), WHITE, 30.0) && near(frame.pixel(at.0 as u32 + 9, at.1 as u32 + 14), [20.0; 3], 45.0)
}

fn corner(c: [u8; 2]) -> (usize, usize) {
    (BAG.0 + CELL * usize::from(c[0]), BAG.1 + CELL * usize::from(c[1]))
}

impl View<'_> {
    /// False: the sign for what lies at his feet is still to be drawn, for something else than these things.
    pub(super) fn raid_signs(&mut self) -> bool {
        let game = self.game;
        let Some(raid) = &game.raid else { return false };
        let kg = raid.bag.kg() + game.worn_kg();
        self.fill(PLATE.0, PLATE.1, PLATE.2, PLATE.3, DARK);
        let weight = if kg > EASY_KG { HEAVY } else { LIGHT };
        // A coin, a weight, and cells.
        for (a, b, w, h, c) in [(8, 7, 10, 10, [232.0, 196.0, 90.0]), (11, 5, 4, 14, [232.0, 196.0, 90.0]), (6, 32, 14, 8, weight), (10, 26, 6, 6, weight), (6, 46, 6, 6, FRAME), (14, 46, 6, 6, FRAME), (6, 54, 6, 6, FRAME), (14, 54, 6, 6, FRAME)] {
            self.fill(PLATE.0 + a, PLATE.1 + b, w, h, c);
        }
        self.number(RIGHT, ROWS[0], raid.bag.worth().min(9999), DOT, WHITE);
        self.number(RIGHT, ROWS[1], kg.round() as u32, DOT, WHITE);
        self.number(RIGHT, ROWS[2], raid.bag.free(), DOT, WHITE);
        let search = raid.search.map(|(n, gone)| {
            let c = &raid.chests[n];
            let (opens, each) = c.stand.chest.takes();
            // As long as the most there can be in it: how much there is nobody knows before.
            (gone as f32 / (opens + each * c.stand.chest.holds().1) as f32, SEARCHES)
        });
        let cures = raid.bodies.get(game.seat()).and_then(|b| b.cure).map(|t| (1.0 - game.player().heal_left as f32 / t.steps.max(1) as f32, CURES));
        let leaves = (raid.leaving > 0).then_some((raid.leaving as f32 / LEAVES as f32, LEAVES_INK));
        if let Some((part, c)) = cures.or(leaves).or(search) {
            let (x, y, w, h) = BAR;
            self.fill(x - 4, y - 4, w + 8, h + 8, DARK);
            self.fill(x, y, ((part.min(1.0) * w as f32).round() as usize).max(1), h, c);
        }
        if raid.leaving > 0 && cures.is_none() {
            let (x, y, w, h) = SECONDS;
            self.fill(x, y, w, h, DARK);
            self.number(x + 38, y + 4, LEAVES.saturating_sub(raid.leaving).div_ceil(super::STEPS_PER_S), 4, LEAVES_INK);
        }
        self.exit_signs();
        if let Some(key) = raid.at_gate.and_then(|g| raid.stage.plan.exits[g].asks).filter(|key| raid.bag.count(*key) == 0) {
            let (x, y, w, h) = ASKS;
            self.fill(x, y, w, h, DARK);
            self.fill(x + 4, y + 10, 12, 9, BARS);
            self.fill(x + 6, y + 4, 8, 6, BARS);
            self.fill(x + 8, y + 6, 4, 4, DARK);
            self.fill(x + 20, y + 18, 32, 3, of(key).paint);
            self.number(x + 52, y + 4, u32::from(key) + FIRST, DOT, WHITE);
        }
        self.body_signs();
        if raid.open {
            self.open_bag();
        }
        if game.chest_before().is_some() && raid.search.is_none() && !game.map_open {
            self.letter(SEARCH_AT, WHITE);
            let (x, y) = (SEARCH_AT.0 + 32, SEARCH_AT.1);
            self.fill(x, y, 26, 26, DARK);
            self.fill(x + 3, y + 5, 20, 5, SEARCHES);
            self.fill(x + 3, y + 12, 20, 11, SEARCHES);
        }
        if let Some(p) = &game.raid {
            // Which kind is in the gun and which comes next.
            let (x, y, w, h) = KINDS_AT;
            self.fill(x, y, w, h, DARK);
            let gun = usize::from(game.player().kit.second);
            for (right, kind) in [(x + 18, p.pouch.loaded[gun]), (x + 36, p.pouch.chosen)] {
                // For which gun says the plate of the guns.
                self.number(right, y + 6, u32::from(kind) % super::rounds::KINDS as u32 + 1, DOT, WHITE);
            }
        }
        let Some(AtFeet { ware, room, stow, .. }) = game.ware_at_his_feet() else { return false };
        // On the island what everybody takes up has the signs that it always had.
        if !game.in_works() && matches!(stow, Stow::Loot(_)) {
            return false;
        }
        if !room && matches!(stow, Stow::Lies(_)) && (game.nearest_find().is_some() || game.loot.iter().any(|l| l.in_reach_of(game.player()))) {
            return false;
        }
        let w = of(ware);
        if room {
            self.letter(PICK_AT, WHITE);
        } else {
            self.fill(PICK_AT.0, PICK_AT.1, 26, 26, DULL);
            self.fill(PICK_AT.0 + 4, PICK_AT.1 + 10, 18, 6, DARK);
        }
        self.fill(PICK_AT.0 + 32, PICK_AT.1, 26, 26, DARK);
        self.fill(PICK_AT.0 + 35, PICK_AT.1 + 3, 20, 20, w.paint);
        self.fill(THING.0, THING.1, THING.2, THING.3, DARK);
        let said = [u32::from(ware) + FIRST, w.worth, u32::from(w.cells[0]) * 10 + u32::from(w.cells[1]), w.kg.round() as u32];
        for (right, n) in THING_RIGHTS.into_iter().zip(said) {
            self.number(right, THING.1 + 4, n, DOT, WHITE);
        }
        true
    }

    /// Where the ways out are from here.
    fn exit_signs(&mut self) {
        let game = self.game;
        let Some(raid) = game.raid.as_ref().filter(|_| game.in_works() && !game.map_open) else { return };
        let me = game.player();
        let mut all: Vec<_> = raid.stage.plan.exits.iter().map(|e| { let m = e.area.middle(); ((m[0] - me.x).hypot(m[2] - me.z), m, e.asks) }).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.truncate(MOST_EXITS);
        self.fill(EXITS.0, EXITS.1, EXITS.2, 4 + all.len() * EXIT_ROW, DARK);
        for (k, (far, m, asks)) in all.into_iter().enumerate() {
            let (x, y) = (EXITS.0, EXITS.1 + 2 + k * EXIT_ROW);
            let open = asks.is_none_or(|key| raid.bag.count(key) > 0);
            let b = super::world::turn_between(me.yaw, (m[0] - me.x).atan2(m[2] - me.z));
            let mut dot = |along: f32, aside: f32, px: f32, c: C| {
                let (u, v) = (b.sin() * along + b.cos() * aside, -b.cos() * along + b.sin() * aside);
                self.fill((x as f32 + 15.0 + u - px / 2.0).round() as usize, (y as f32 + 12.0 + v - px / 2.0).round() as usize, px as usize, px as usize, c);
            };
            (-4..2).for_each(|k| dot(k as f32 * 2.0, 0.0, 3.0, LIGHT));
            let tip = if open { OPENS } else { BARS };
            [(4.0, -4.0), (4.0, 4.0), (5.0, -2.0), (5.0, 2.0), (5.0, 0.0), (8.0, 0.0)].into_iter().for_each(|(a, s)| dot(a, s, 3.0, tip));
            self.number(x + 78, y + 4, (far.round() as u32).min(999), DOT, WHITE);
            let up = m[1] - me.y;
            if up.abs() > 1.6 {
                self.fill(x + 82, y + if up > 0.0 { 3 } else { 16 }, 13, 5, SEARCHES);
            }
            if let Some(key) = asks {
                self.fill(x + 100, y + 19, 32, 3, of(key).paint);
                self.number(x + 132, y + 4, u32::from(key) + FIRST, DOT, WHITE);
            }
        }
    }

    /// Rows of a mark, a bar and two small signs: blood, and what is broken.
    fn body_signs(&mut self) {
        let game = self.game;
        let Some(body) = game.raid.as_ref().and_then(|r| r.bodies.get(game.seat())) else { return };
        self.fill(BODY.0, BODY.1, BODY.2, BODY.3, DARK);
        let row = |k: usize| (BODY.0 + 24, BODY.1 + 5 + k * ROW);
        // Head, chest, belly, arms and legs, left and right.
        const MARKS: [&[[usize; 4]]; 7] = [&[[5, 0, 7, 8]], &[[2, 0, 13, 8]], &[[4, 0, 9, 8]], &[[2, 0, 4, 8]], &[[11, 0, 4, 8]], &[[4, 0, 4, 9]], &[[9, 0, 4, 9]]];
        for (k, l) in body.limbs.iter().enumerate() {
            let (x, y) = row(k);
            MARKS[k].iter().for_each(|m| self.fill(BODY.0 + 3 + m[0], y + m[1], m[2], m[3], [150.0, 160.0, 170.0]));
            let part = l.hp / super::body::FULL[k];
            self.fill(x, y + 1, LONG, 7, EMPTY);
            let long = if l.hp > 0.0 { ((part * LONG as f32).round() as usize).clamp(1, LONG) } else { 0 };
            self.fill(x, y + 1, long, 7, if part > 0.6 { [226.0; 3] } else if part > 0.3 { [240.0, 200.0, 96.0] } else { [232.0, 92.0, 70.0] });
            if l.bleeds > 0 {
                self.fill(x + LONG + 5, y + 1, 7, 7, BLOOD[usize::from(l.bleeds) - 1]);
            }
            if l.broken {
                self.fill(x + LONG + 15, y + 1, 7, 7, BROKEN);
            }
        }
        for (k, c) in [(0, FOOD), (1, DRINK)] {
            let (x, y) = row(7 + k);
            self.fill(BODY.0 + 8, y + 1, 7, 7, c);
            self.fill(x, y + 1, LONG, 7, EMPTY);
            self.fill(x, y + 1, (body.meters[k] / 100.0 * LONG as f32).round() as usize, 7, c);
        }
        let (x, y) = row(9);
        if body.pain > 0 {
            self.fill(x + 2, y, 10, 9, PAIN);
        }
        if body.stilled > 0 {
            self.fill(x + 22, y, 10, 9, STILLED);
        }
    }

    /// A padlock beside the sign for a door that is locked.
    pub(super) fn lock_sign(&mut self, door: usize) {
        let game = self.game;
        let Some(key) = game.wants_key(door) else { return };
        let ((x, y), c) = (LOCK_AT, if game.raid.as_ref().is_some_and(|r| r.bag.count(key) > 0) { OPENS } else { BARS });
        self.fill(x, y, 26, 26, WHITE);
        self.fill(x + 8, y + 4, 10, 9, c);
        self.fill(x + 11, y + 7, 4, 6, WHITE);
        self.fill(x + 5, y + 12, 16, 11, c);
        self.fill(x + 12, y + 15, 3, 5, DARK);
    }

    fn letter(&mut self, at: (usize, usize), c: C) {
        self.fill(at.0, at.1, 26, 26, c);
        for (a, b, w, h) in [(8, 5, 3, 16), (8, 5, 11, 3), (8, 12, 8, 3)] {
            self.fill(at.0 + a, at.1 + b, w, h, [20.0; 3]);
        }
    }

    fn open_bag(&mut self) {
        let game = self.game;
        let Some(raid) = &game.raid else { return };
        let (wide, high) = (CELL * usize::from(ACROSS), CELL * usize::from(DOWN));
        self.fill(BAG.0 - 5, BAG.1 - 5, wide + 10, high + 10, FRAME);
        self.fill(BAG.0, BAG.1, wide, high, DARK);
        for c in (0..DOWN).flat_map(|y| (0..ACROSS).map(move |x| [x, y])) {
            let (x, y) = corner(c);
            self.fill(x + 1, y + 1, CELL - 2, CELL - 2, EMPTY);
        }
        for (n, p) in raid.bag.all.iter().enumerate() {
            let ((x, y), [w, h]) = (corner(p.at), p.cells().map(|c| CELL * usize::from(c)));
            self.fill(x + 1, y + 1, w - 2, h - 2, if n == raid.chosen { WHITE } else { DARK });
            self.fill(x + 4, y + 4, w - 8, h - 8, of(p.ware).paint);
            self.fill(x + 5, y + 5, 26, 19, DARK);
            self.number(x + 30, y + 7, u32::from(p.ware) + FIRST, DOT, WHITE);
            self.fill(x + 23, y + 24, 8, 7, if p.turned { WHITE } else { DARK });
        }
        // Of the chosen one: worth and weight.
        if let Some(p) = raid.bag.all.get(raid.chosen) {
            let y = BAG.1 + high + 8;
            self.fill(BAG.0 - 5, y, 100, 23, DARK);
            self.number(BAG.0 + 45, y + 4, of(p.ware).worth, DOT, WHITE);
            self.number(BAG.0 + 88, y + 4, of(p.ware).kg.round() as u32, DOT, WHITE);
        }
    }
}

/// The works from above in place of their roof, the far side first: the walls of the ground floor, its doors, what stands there, and the gate.
pub(super) fn floor_plan(game: &Battle, across: usize) -> Vec<C> {
    let raid = game.raid.as_ref().expect("a raid");
    let plan = &raid.stage.plan;
    let scale = game.config.size_m / across as f32;
    let [low, high] = plan.bounds;
    let mut out = vec![[64.0, 70.0, 66.0]; across * across];
    let mut paint = |lo: [f32; 2], hi: [f32; 2], c: C| {
        let cell = |v: f32| ((v / scale).round().max(0.0) as usize).min(across);
        for z in cell(lo[1])..cell(hi[1]).max(cell(lo[1]) + 1).min(across) {
            out[(across - 1 - z) * across + cell(lo[0])..(across - 1 - z) * across + cell(hi[0]).max(cell(lo[0]) + 1).min(across)].fill(c);
        }
    };
    paint(low, high, [146.0, 142.0, 134.0]);
    for h in plan.houses.iter().filter(|h| (h.floor - GROUND).abs() < 0.1 && h.lo != low) {
        paint(h.lo, h.hi, [172.0, 160.0, 138.0]);
    }
    for e in &plan.exits {
        paint(e.area.lo, e.area.hi, if e.asks.is_some() { BARRED } else { GATE });
    }
    let eye = GROUND + 1.1;
    for b in game.blocks.iter().filter(|b| b.y[0] < eye && b.y[1] > eye) {
        match b.solid {
            Solid::Wall => paint(b.lo, b.hi, [58.0, 60.0, 66.0]),
            Solid::Door => paint(b.lo, b.hi, [150.0, 96.0, 60.0]),
            _ => {}
        }
    }
    // What goes over the hall is drawn as a pale line on both sides.
    for b in game.blocks.iter().filter(|b| b.solid == Solid::Wall && b.y[0] > ABOVE + 0.9 && b.y[1] < ABOVE + 1.2) {
        paint(b.lo, b.hi, [186.0, 178.0, 120.0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::bag::Put;
    use super::super::raid::Lies;
    use super::super::video::streamed;
    use super::super::wares::CARTON;
    use super::super::{BattleConfig, StepInput};
    use super::*;

    fn raid(seed: u64, dark: f32) -> Battle {
        let mut b = Battle::new(seed, BattleConfig { bots: 0, ..BattleConfig::raid(dark) });
        b.third = false;
        b
    }

    /// Read clean and as a stream leaves it.
    fn both(b: &Battle, what: &str) -> RaidSigns {
        let clean = b.frame();
        let said = read(&clean);
        // The end of a bar may be a point or two farther.
        let whole = |b: &BodySigns| BodySigns { meters: b.meters.map(|v| (v * 11.0).round()), parts: b.parts.map(|p| PartSign { left: (p.left * 11.0).round(), ..p }), ..*b };
        let but_bars = |s: &RaidSigns| RaidSigns { searching: None, leaving: None, exits: s.exits.iter().map(|e| ExitSign { bearing: 0.0, ..*e }).collect(), treating: s.treating.map(|v| (v * 10.0).round()), body: s.body.as_ref().map(whole), ..s.clone() };
        let through = read(&streamed(&clean, 10.0));
        assert!([(said.searching, through.searching), (said.leaving, through.leaving)].iter().all(|(a, b)| a.zip(*b).is_none_or(|(a, b)| (a - b).abs() < 0.02)), "{what}: {said:?} and {through:?}");
        assert_eq!(but_bars(&through), but_bars(&said), "{what}: through a stream");
        assert_eq!((through.searching.is_some(), through.leaving.is_some()), (said.searching.is_some(), said.leaving.is_some()), "{what}");
        said
    }

    fn lay(b: &mut Battle, ware: u8) {
        let me = b.player();
        let at = [me.x, me.y, me.z];
        let r = b.raid.as_mut().unwrap();
        r.lying.clear();
        r.lying.push(Lies { ware, at, found: true, left: super::super::wares::whole(ware), taken: false });
    }

    /// By the camera on his chest the player reads them off the picture that is bent straight for its eye: there they have to stand as they stood.
    #[test]
    fn in_the_straight_picture_they_say_the_same() {
        use super::super::bodycam_eyes::{for_the_eye, level_on};
        let mut b = Battle::new(985_412, BattleConfig { size_m: 400.0, bots: 1, like: false, ..BattleConfig::field() });
        (b.config.like, b.air, b.goes_on) = (true, None, true);
        b.set_down(200.0, 200.0, 0.4);
        (b.loot.clear(), b.lying.clear());
        (b.fighters[0].armed, b.fighters[0].mag) = (true, 30);
        let mut same = |b: &mut Battle, what: &str| {
            let frame = b.frame();
            let (bent, straight) = (read(&frame), read(&for_the_eye(&frame, &level_on(&frame).expect("the camera on his chest"), 0.0)));
            assert_eq!(bent, straight, "{what}");
            bent
        };
        b.raid.as_mut().unwrap().bodies[0].limbs[5].hp *= 0.4;
        b.raid.as_mut().unwrap().bodies[0].limbs[5].bleeds = 2;
        let s = same(&mut b, "hurt");
        assert!(s.kg.is_some() && s.rounds.is_some() && s.body.is_some_and(|d| d.parts[5].bleeds == 2 && d.parts[5].left < 0.5), "{s:?}");
        lay(&mut b, 12);
        assert!(same(&mut b, "at his feet").thing.is_some());
        b.raid.as_mut().unwrap().open = true;
        assert!(same(&mut b, "the open bag").bag.is_some());
    }

    #[test]
    fn the_ways_out_are_read_with_where_they_are_and_what_they_want() {
        for (seed, dark) in [(1, 0.0), (2, 1.0)] {
            let mut b = raid(seed, dark);
            let plan = b.raid.as_ref().unwrap().stage.plan.exits.iter().map(|e| (e.area.middle(), e.asks)).collect::<Vec<_>>();
            for turn in 0..6 {
                b.fighters[0].yaw = turn as f32 * 1.05 - 3.0;
                let s = both(&b, "the ways out").exits;
                assert_eq!(s.len(), plan.len());
                let me = b.player();
                for e in &s {
                    let fits = |(m, asks): &([f32; 3], Option<u8>)| ((m[0] - me.x).hypot(m[2] - me.z) - e.metres as f32).abs() < 1.0 && *asks == e.key && e.open == asks.is_none()
                        && super::super::world::turn_between(me.yaw + e.bearing, (m[0] - me.x).atan2(m[2] - me.z)).abs() < 0.2;
                    assert!(plan.iter().any(fits), "{e:?}");
                }
            }
            let key = plan.iter().find_map(|p| p.1).expect("a gate that wants a key");
            b.raid.as_mut().unwrap().bag.takes(key, true, 0.0);
            assert!(read(&b.frame()).exits.iter().all(|e| e.open || e.key != Some(key)));
            // And while he goes out it counts down.
            b.raid.as_mut().unwrap().leaving = LEAVES / 2;
            assert_eq!(both(&b, "going out").seconds, Some((LEAVES - LEAVES / 2).div_ceil(super::super::STEPS_PER_S)));
        }
    }

    #[test]
    fn what_he_carries_is_read_by_day_and_by_night() {
        for (seed, dark) in [(1, 0.0), (2, 1.0), (3, 0.0), (4, 1.0)] {
            let mut b = raid(seed, dark);
            b.raid.as_mut().unwrap().lying.clear();
            for ware in [12u8, 19, 14, 11, 12, 18] {
                let s = both(&b, "the plate");
                let r = b.raid.as_ref().unwrap();
                let kg = r.bag.kg() + b.worn_kg();
                assert_eq!((s.worth, s.kg, s.free, s.slowed), (Some(r.bag.worth()), Some(kg.round() as u32), Some(r.bag.free()), kg > EASY_KG), "seed {seed}");
                assert!(s.rounds == Some([0, 0]) && s.bag.is_none() && s.searching.is_none() && s.leaving.is_none() && s.thing.is_none());
                b.raid.as_mut().unwrap().bag.takes(ware, true, 0.0);
            }
        }
    }

    #[test]
    fn what_lies_at_his_feet_is_read_and_whether_it_goes_in() {
        let mut b = raid(3, 0.0);
        for ware in 0..WARES.len() as u8 {
            lay(&mut b, ware);
            let w = of(ware);
            let s = both(&b, w.name);
            assert_eq!(s.thing, Some(Thing { ware, worth: w.worth, cells: w.cells, kg: w.kg.round() as u32, room: true }), "{}", w.name);
            assert!(super::super::player::read_signs(&b.frame()).can_pick);
        }
        while b.raid.as_mut().unwrap().bag.takes(12, true, 0.0) {}
        b.raid.as_mut().unwrap().pouch = super::super::rounds::Pouch { others: [0; super::super::rounds::CODES], chosen: 2, loaded: [1, 0] };
        assert_eq!(both(&b, "other rounds").rounds, Some([1, 2]));
        lay(&mut b, 12);
        assert_eq!(both(&b, "too heavy").thing.map(|t| t.room), Some(false));
        let said = super::super::player::read_signs(&b.frame());
        assert!(!said.can_pick && said.worse, "the dull sign of every match");
    }

    #[test]
    fn a_gun_beside_it_is_named_when_the_key_would_take_that() {
        use super::super::kit::{Find, Lying, Parts, Piece};
        let mut b = raid(3, 0.0);
        lay(&mut b, 14);
        let gun = Find::Gun(Piece { gun: 1, mag: 30, parts: Parts::default() });
        let me = b.player();
        let at = [me.x + 0.2, me.y, me.z];
        b.lying.push(Lying { what: gun, at, taken: false });
        let named = |b: &Battle| (both(b, "a gun and a thing").thing.map(|t| t.ware), super::super::kit_signs::read(&b.frame()).found);
        assert_eq!(named(&b), (Some(14), None));
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(1)]).unwrap();
        assert_eq!(named(&b), (None, Some(gun)));
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(1)]).unwrap();
        assert!(b.player().kit.other.is_some_and(|p| p.gun == 1));
    }

    #[test]
    fn the_open_bag_is_read_thing_by_thing() {
        for seed in 0..4 {
            let mut b = raid(seed, 0.0);
            let mut dice = sandbox_world::rng::Rng::new(seed);
            for _ in 0..14 {
                b.raid.as_mut().unwrap().bag.takes(dice.below(WARES.len() as u32) as u8, true, 0.0);
            }
            b.act_unseen(&[StepInput::hold(&["Tab"], 1), StepInput { scroll: -1, ..StepInput::default() }]).unwrap();
            let r = b.raid.as_ref().unwrap();
            assert!(r.open && r.chosen == 1);
            let mut there: Vec<Packed> = r.bag.all.iter().enumerate().map(|(n, p)| Packed { ware: p.ware, at: p.at, turned: p.turned, chosen: n == r.chosen }).collect();
            there.sort_by_key(|p| (p.at[1], p.at[0]));
            assert_eq!(both(&b, "the bag").bag, Some(there));
        }
        // One on its side.
        let mut b = raid(1, 0.0);
        let r = b.raid.as_mut().unwrap();
        (r.open, r.bag.all) = (true, vec![Put { ware: 13, at: [4, 2], turned: true, found: true, left: 100 }]);
        assert_eq!(both(&b, "on its side").bag, Some(vec![Packed { ware: 13, at: [4, 2], turned: true, chosen: true }]));
    }

    #[test]
    fn the_search_and_the_way_out_are_read_as_they_go_on() {
        let mut b = raid(5, 0.0);
        let s = b.raid.as_ref().unwrap().chests[0].stand;
        b.raid.as_mut().unwrap().chests[0].left = vec![CARTON; 3];
        b.raid.as_mut().unwrap().lying.clear();
        let f = &mut b.fighters[0];
        (f.x, f.y, f.z, f.yaw) = (s.before[0], s.before[1], s.before[2], (s.at[0] - s.before[0]).atan2(s.at[2] - s.before[2]));
        assert!(both(&b, "before it").can_search);
        b.act_unseen(&[StepInput::hold(&["f"], 1)]).unwrap();
        let mut before = 0.0;
        for _ in 0..3 {
            b.act_unseen(&[StepInput::wait(20)]).unwrap();
            let said = both(&b, "searching");
            let part = said.searching.expect("it goes on");
            assert!(part > before + 0.05 && said.leaving.is_none() && !said.can_search, "{part} after {before}");
            before = part;
        }
        let mut b = raid(5, 1.0);
        let gate = b.raid.as_ref().unwrap().stage.plan.gate().middle();
        let f = &mut b.fighters[0];
        (f.x, f.y, f.z) = (gate[0], gate[1], gate[2]);
        b.act_unseen(&[StepInput::wait(LEAVES / 2)]).unwrap();
        let said = both(&b, "leaving");
        assert!((said.leaving.unwrap() - 0.5).abs() < 0.03 && said.searching.is_none(), "{said:?}");
    }

    #[test]
    fn a_lock_is_seen_and_whether_he_has_the_key_and_so_is_what_a_gate_wants() {
        use super::super::wares::{EAST_KEY, STRONG_KEY, WEST_KEY};
        let mut b = raid(4, 0.0);
        let plan = b.raid.as_ref().unwrap().stage.plan.clone();
        let d = b.raid.as_ref().unwrap().locks[0].0 as usize;
        let door = *b.door(d);
        let f = &mut b.fighters[0];
        (f.x, f.y, f.z, f.yaw) = (door.at[0] + 1.2 * door.out.sin(), door.at[1], door.at[2] + 1.2 * door.out.cos(), door.out + std::f32::consts::PI);
        assert_eq!(both(&b, "locked").locked, Some(false));
        b.raid.as_mut().unwrap().bag.takes(STRONG_KEY, true, 0.0);
        assert_eq!(both(&b, "with the key").locked, Some(true));
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(20)]).unwrap();
        assert_eq!(both(&b, "open").locked, None);
        for (gate, key) in [(1, WEST_KEY), (2, EAST_KEY)] {
            let at = plan.exits[gate].area.middle();
            let f = &mut b.fighters[0];
            (f.x, f.y, f.z) = (at[0], at[1], at[2]);
            b.act_unseen(&[StepInput::wait(30)]).unwrap();
            let s = both(&b, "a gate");
            assert_eq!((s.asks, s.leaving), (Some(key), None));
            b.raid.as_mut().unwrap().bag.takes(key, true, 0.0);
            b.act_unseen(&[StepInput::wait(30)]).unwrap();
            let s = both(&b, "a gate with its key");
            assert!(s.asks.is_none() && s.leaving.is_some());
        }
    }

    #[test]
    fn every_part_of_the_body_is_read_with_what_is_wrong_with_it() {
        let mut dice = sandbox_world::rng::Rng::new(8);
        for seed in 0..6 {
            let mut b = raid(seed, f32::from(u8::from(seed % 2 == 0)));
            let body = &mut b.raid.as_mut().unwrap().bodies[0];
            for (k, l) in body.limbs.iter_mut().enumerate() {
                (l.hp, l.bleeds, l.broken) = (super::super::body::FULL[k] * [0.0, 0.18, 0.45, 0.73, 1.0][dice.below(5) as usize], dice.below(3) as u8, k > 2 && dice.below(2) == 0);
            }
            (body.pain, body.stilled, body.meters) = (dice.below(2) * 50, dice.below(2) * 50, [dice.range_f32(0.0, 100.0), dice.range_f32(0.0, 100.0)]);
            let was = *body;
            let s = both(&b, "the body").body.expect("a plate");
            for k in 0..7 {
                let (l, p) = (was.limbs[k], s.parts[k]);
                assert!((l.hp / super::super::body::FULL[k] - p.left).abs() < 0.03 && l.bleeds == p.bleeds && l.broken == p.broken, "seed {seed} part {k}: {l:?} {p:?}");
            }
            assert!((0..2).all(|k| (was.meters[k] / 100.0 - s.meters[k]).abs() < 0.03) && s.hurts == (was.pain > 0) && s.stilled == (was.stilled > 0));
        }
        let mut b = raid(1, 0.0);
        b.raid.as_mut().unwrap().bodies[0].limbs[1].hp = 40.0;
        b.act_unseen(&[StepInput::hold(&["7"], 1), StepInput::wait(44)]).unwrap();
        assert!((both(&b, "treating").treating.unwrap() - 0.5).abs() < 0.04);
    }

    #[test]
    fn no_other_match_is_read_for_one() {
        for seed in [3, 7] {
            let mut b = Battle::new(seed, BattleConfig { bots: 1, ..BattleConfig::official_close() });
            let home = b.houses[seed as usize].clone();
            b.set_down((home.lo[0] + home.hi[0]) / 2.0, home.lo[1] - 6.0, 0.0);
            b.act_unseen(&[StepInput::hold(&["Tab"], 1), StepInput::hold(&["g"], 1)]).unwrap();
            assert_eq!(both(&b, "the island"), RaidSigns::default());
        }
    }

    #[test]
    fn the_map_shows_the_plan_with_the_gate_and_where_he_is() {
        let mut b = raid(6, 0.0);
        b.map_open = true;
        let frame = b.frame();
        assert!(super::super::player::read_signs(&frame).map_open);
        let scale = b.config.size_m / 480.0;
        let on = |x: f32, z: f32| frame.pixel(272 + (x / scale) as u32, 48 + 479 - (z / scale) as u32);
        let gate = b.raid.as_ref().unwrap().stage.plan.gate().middle();
        assert!(near(on(gate[0], gate[2]), GATE, 8.0), "{:?}", on(gate[0], gate[2]));
        let me = b.player();
        let (x, z) = super::super::player::read_place(&frame, me.yaw).expect("his mark");
        let cell = b.config.size_m / super::super::player::GRID as f32;
        assert!((x * cell - me.x).hypot(z * cell - me.z) < 1.5, "{x},{z} and {},{}", me.x, me.z);
    }
}
