//! Everything that can be carried out of a raid, as one table: what it is worth, what it weighs, how many cells of the bag it takes and what it looks like;
//! then what lies in which kind of room, and what stands there to be searched. Every number is ours and assumed. Whoever adds a kind of thing adds a line
//! here and nothing elsewhere: the bag, the signs and the picture ask this table.

use sandbox_world::rng::Rng;

use super::world::LootKind;

/// What a thing is for. The rules ask only for rounds and medical things so far; the others only have their worth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Goods,
    /// A carton of [`CARTON_HOLDS`] rounds of a kind and for a gun, both in one number (rounds.rs).
    Rounds(u8),
    Thrown(LootKind),
    Gun(u8),
    Part { slot: u8, kind: u8 },
    Armour { vest: bool, level: u8 },
    /// What answers one of the wounds a part of the body can have (body.rs).
    Cure(Cure),
    /// How much it stills hunger and thirst, of a hundred.
    Meal { food: i8, drink: i8 },
    /// Opens what is locked, and stays with him.
    Key,
    /// Dressings stop what bleeds a little; the kit gives health back and stops most.
    Medical { heals: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cure {
    Tourniquet,
    Splint,
    Painkillers,
    Surgery,
}

impl Sort {
    /// Whether he lets go of it for something of more worth: what he may need himself he keeps.
    pub fn is_goods(self) -> bool {
        matches!(self, Sort::Goods | Sort::Gun(_) | Sort::Part { .. } | Sort::Armour { .. })
    }
}

/// How it is drawn where it lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Box,
    Case,
    Roll,
    Tin,
    Board,
    Heap,
    Key,
}

#[derive(Clone, Copy, Debug)]
pub struct Ware {
    pub name: &'static str,
    pub sort: Sort,
    pub worth: u32,
    pub kg: f32,
    /// Across and down.
    pub cells: [u8; 2],
    pub form: Form,
    pub paint: [f32; 3],
}

const fn ware(name: &'static str, sort: Sort, worth: u32, kg: f32, cells: [u8; 2], form: Form, paint: [f32; 3]) -> Ware {
    Ware { name, sort, worth, kg, cells, form, paint }
}

pub const CARTON: u8 = 0;
pub const MEDKIT: u8 = 1;
/// Rounds in a carton.
pub const CARTON_HOLDS: u32 = 30;

pub const DRESSING: u8 = 2;
pub const SOFT_CARTON: u8 = 23;
pub const HARD_CARTON: u8 = 24;
pub const GRENADE: u8 = 25;
pub const SMOKE: u8 = 26;
pub const STUN: u8 = 27;
/// The first gun, the first helmet, the first vest and the first part; the others of each follow.
pub const GUN: u8 = 28;
pub const HELMET: u8 = 32;
pub const VEST: u8 = 35;
pub const PART: u8 = 38;
pub const STRONG_KEY: u8 = 20;
pub const WEST_KEY: u8 = 21;
pub const EAST_KEY: u8 = 22;

/// The cartons for the other three guns, three kinds for each, stand at the end of the table.
const MORE_CARTONS: u8 = 62;

/// The carton of a kind of rounds for a gun.
pub fn carton(kind: u8, gun: u8) -> u8 {
    if gun == 0 { [CARTON, SOFT_CARTON, HARD_CARTON][kind as usize % 3] } else { MORE_CARTONS + (gun % 4 - 1) * 3 + kind % 3 }
}

pub const WARES: [Ware; 71] = [
    ware("carton of rounds", Sort::Rounds(0), 30, 0.45, [1, 1], Form::Box, [118.0, 116.0, 72.0]),
    ware("medkit", Sort::Medical { heals: true }, 90, 0.9, [1, 1], Form::Case, [214.0, 210.0, 202.0]),
    ware("dressings", Sort::Medical { heals: false }, 35, 0.1, [1, 1], Form::Roll, [226.0, 220.0, 206.0]),
    ware("scrap steel", Sort::Goods, 25, 4.0, [2, 2], Form::Heap, [112.0, 92.0, 78.0]),
    ware("tin of bolts", Sort::Goods, 20, 1.2, [1, 1], Form::Tin, [128.0, 134.0, 140.0]),
    ware("coil of copper", Sort::Goods, 110, 3.2, [2, 1], Form::Roll, [186.0, 104.0, 62.0]),
    ware("bearing", Sort::Goods, 85, 0.8, [1, 1], Form::Tin, [168.0, 174.0, 180.0]),
    ware("pressure gauge", Sort::Goods, 130, 0.6, [1, 1], Form::Tin, [198.0, 174.0, 92.0]),
    ware("set of drills", Sort::Goods, 160, 1.5, [2, 1], Form::Case, [46.0, 92.0, 124.0]),
    ware("welding rods", Sort::Goods, 60, 2.5, [2, 1], Form::Box, [150.0, 74.0, 52.0]),
    ware("hand drill", Sort::Goods, 240, 2.8, [2, 2], Form::Case, [206.0, 142.0, 44.0]),
    ware("pump valve", Sort::Goods, 150, 3.5, [2, 1], Form::Heap, [84.0, 112.0, 96.0]),
    ware("motor", Sort::Goods, 380, 11.0, [3, 2], Form::Heap, [70.0, 96.0, 128.0]),
    ware("battery", Sort::Goods, 190, 4.5, [2, 1], Form::Case, [70.0, 140.0, 152.0]),
    ware("circuit board", Sort::Goods, 210, 0.3, [1, 1], Form::Board, [48.0, 122.0, 76.0]),
    ware("ledger", Sort::Goods, 70, 0.7, [1, 1], Form::Board, [112.0, 58.0, 54.0]),
    ware("radio set", Sort::Goods, 320, 2.2, [2, 2], Form::Case, [92.0, 98.0, 74.0]),
    ware("tin of coffee", Sort::Goods, 55, 0.6, [1, 1], Form::Tin, [122.0, 66.0, 42.0]),
    ware("lens in its case", Sort::Goods, 420, 0.5, [1, 1], Form::Case, [138.0, 104.0, 176.0]),
    ware("platinum wire", Sort::Goods, 650, 0.2, [1, 1], Form::Roll, [214.0, 216.0, 222.0]),
    ware("key of the strongroom", Sort::Key, 60, 0.05, [1, 1], Form::Key, [206.0, 174.0, 74.0]),
    ware("key of the west gate", Sort::Key, 40, 0.05, [1, 1], Form::Key, [96.0, 150.0, 206.0]),
    ware("key of the east gate", Sort::Key, 40, 0.05, [1, 1], Form::Key, [206.0, 96.0, 84.0]),
    ware("carton of soft rounds", Sort::Rounds(1), 40, 0.45, [1, 1], Form::Box, [176.0, 120.0, 92.0]),
    ware("carton of hard rounds", Sort::Rounds(2), 70, 0.55, [1, 1], Form::Box, [84.0, 96.0, 110.0]),
    ware("grenade", Sort::Thrown(LootKind::Grenade), 60, 0.6, [1, 1], Form::Tin, [74.0, 92.0, 58.0]),
    ware("smoke grenade", Sort::Thrown(LootKind::Smoke), 40, 0.5, [1, 1], Form::Tin, [150.0, 156.0, 150.0]),
    ware("stun grenade", Sort::Thrown(LootKind::Stun), 70, 0.35, [1, 1], Form::Tin, [84.0, 108.0, 152.0]),
    ware("rifle of the first kind", Sort::Gun(0), 420, 3.6, [5, 2], Form::Case, [52.0, 54.0, 58.0]),
    ware("rifle of the second kind", Sort::Gun(1), 390, 4.3, [5, 2], Form::Case, [110.0, 76.0, 48.0]),
    ware("short gun", Sort::Gun(2), 240, 2.5, [3, 2], Form::Case, [60.0, 62.0, 56.0]),
    ware("long rifle", Sort::Gun(3), 460, 4.6, [5, 2], Form::Case, [96.0, 84.0, 62.0]),
    ware("light helmet", Sort::Armour { vest: false, level: 1 }, 70, 1.0, [2, 2], Form::Heap, [120.0, 116.0, 96.0]),
    ware("helmet", Sort::Armour { vest: false, level: 2 }, 150, 1.6, [2, 2], Form::Heap, [92.0, 104.0, 80.0]),
    ware("helmet with a visor", Sort::Armour { vest: false, level: 3 }, 340, 3.2, [2, 2], Form::Heap, [70.0, 78.0, 88.0]),
    ware("light vest", Sort::Armour { vest: true, level: 1 }, 90, 4.0, [3, 2], Form::Case, [126.0, 118.0, 92.0]),
    ware("vest", Sort::Armour { vest: true, level: 2 }, 190, 6.5, [3, 3], Form::Case, [86.0, 98.0, 78.0]),
    ware("heavy vest", Sort::Armour { vest: true, level: 3 }, 430, 9.0, [3, 3], Form::Case, [66.0, 74.0, 84.0]),
    ware("red dot", Sort::Part { slot: 0, kind: 1 }, 90, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("holo sight", Sort::Part { slot: 0, kind: 2 }, 110, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("two power sight", Sort::Part { slot: 0, kind: 3 }, 130, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("three power sight", Sort::Part { slot: 0, kind: 4 }, 150, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("four power scope", Sort::Part { slot: 0, kind: 5 }, 190, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("six power scope", Sort::Part { slot: 0, kind: 6 }, 230, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("compensator", Sort::Part { slot: 1, kind: 1 }, 80, 0.3, [1, 1], Form::Tin, [58.0, 60.0, 66.0]),
    ware("flash hider", Sort::Part { slot: 1, kind: 2 }, 70, 0.3, [1, 1], Form::Tin, [58.0, 60.0, 66.0]),
    ware("silencer", Sort::Part { slot: 1, kind: 3 }, 210, 0.3, [1, 1], Form::Tin, [58.0, 60.0, 66.0]),
    ware("upright grip", Sort::Part { slot: 2, kind: 1 }, 50, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("angled grip", Sort::Part { slot: 2, kind: 2 }, 55, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("light grip", Sort::Part { slot: 2, kind: 3 }, 45, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("longer magazine", Sort::Part { slot: 3, kind: 1 }, 75, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("quick magazine", Sort::Part { slot: 3, kind: 2 }, 85, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("gun lamp", Sort::Part { slot: 4, kind: 1 }, 65, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("laser", Sort::Part { slot: 4, kind: 2 }, 95, 0.3, [1, 1], Form::Case, [58.0, 60.0, 66.0]),
    ware("tourniquet", Sort::Cure(Cure::Tourniquet), 45, 0.1, [1, 1], Form::Roll, [210.0, 96.0, 40.0]),
    ware("splint", Sort::Cure(Cure::Splint), 50, 0.3, [1, 1], Form::Board, [206.0, 176.0, 60.0]),
    ware("painkillers", Sort::Cure(Cure::Painkillers), 65, 0.05, [1, 1], Form::Tin, [214.0, 120.0, 150.0]),
    ware("surgery kit", Sort::Cure(Cure::Surgery), 260, 0.9, [2, 1], Form::Case, [70.0, 150.0, 140.0]),
    ware("bottle of water", Sort::Meal { food: 0, drink: 60 }, 30, 0.6, [1, 1], Form::Tin, [96.0, 160.0, 206.0]),
    ware("fruit juice", Sort::Meal { food: 5, drink: 25 }, 25, 0.4, [1, 1], Form::Box, [222.0, 150.0, 60.0]),
    ware("crackers", Sort::Meal { food: 15, drink: -5 }, 20, 0.2, [1, 1], Form::Box, [196.0, 164.0, 104.0]),
    ware("tinned meat", Sort::Meal { food: 60, drink: -10 }, 45, 0.5, [1, 1], Form::Tin, [168.0, 66.0, 54.0]),
    // By what thirty rounds of each weigh, 16, 21 and 24 g about, and their box.
    ware("carton for the second rifle", Sort::Rounds(3), 30, 0.55, [1, 1], Form::Box, [150.0, 92.0, 62.0]),
    ware("carton of soft ones for the second rifle", Sort::Rounds(4), 40, 0.55, [1, 1], Form::Box, [184.0, 128.0, 100.0]),
    ware("carton of hard ones for the second rifle", Sort::Rounds(5), 70, 0.6, [1, 1], Form::Box, [110.0, 70.0, 56.0]),
    ware("carton for the short gun", Sort::Rounds(6), 30, 0.7, [1, 1], Form::Box, [70.0, 104.0, 138.0]),
    ware("carton of soft ones for the short gun", Sort::Rounds(7), 40, 0.7, [1, 1], Form::Box, [112.0, 146.0, 172.0]),
    ware("carton of hard ones for the short gun", Sort::Rounds(8), 70, 0.75, [1, 1], Form::Box, [48.0, 70.0, 98.0]),
    ware("carton for the long rifle", Sort::Rounds(9), 30, 0.8, [1, 1], Form::Box, [196.0, 188.0, 160.0]),
    ware("carton of soft ones for the long rifle", Sort::Rounds(10), 40, 0.8, [1, 1], Form::Box, [216.0, 196.0, 176.0]),
    ware("carton of hard ones for the long rifle", Sort::Rounds(11), 70, 0.85, [1, 1], Form::Box, [156.0, 156.0, 150.0]),
];

/// What is in a thing when nothing of it was used: the rounds of a carton, of all else a hundred of a hundred.
pub fn whole(ware: u8) -> u8 {
    if matches!(of(ware).sort, Sort::Rounds(_)) { CARTON_HOLDS as u8 } else { 100 }
}

pub fn of(ware: u8) -> &'static Ware {
    &WARES[ware as usize]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Use {
    Hall,
    Stores,
    /// Behind locked doors: what is worth most.
    Strongroom,
    Workshop,
    Office,
    Canteen,
    Lockers,
    FirstAid,
    Pumps,
    Passage,
    /// Where the way out is.
    Gate,
    /// Where a flat is lived in.
    Living,
}

impl Use {
    /// What lies there: a thing, and how often among the others.
    fn holds(self) -> &'static [(u8, u32)] {
        match self {
            Use::Hall => &[(3, 5), (4, 4), (5, 2), (6, 3), (9, 3), (0, 1)],
            Use::Stores => &[(4, 3), (5, 4), (6, 4), (9, 3), (11, 3), (13, 3), (12, 2), (0, 2), (18, 1)],
            Use::Strongroom => &[(18, 3), (19, 2), (12, 2), (16, 3), (13, 2), (10, 2), (14, 3), (24, 3), (34, 1), (37, 1), (46, 1), (57, 2)],
            Use::Workshop => &[(6, 3), (7, 4), (8, 4), (10, 4), (4, 2), (14, 2), (12, 2), (44, 1), (47, 1), (50, 1), (52, 1)],
            Use::Office => &[(15, 5), (14, 4), (16, 3), (17, 2), (18, 2), (19, 1)],
            Use::Canteen => &[(17, 4), (2, 2), (4, 1), (13, 1), (16, 1), (58, 4), (59, 3), (60, 3), (61, 3)],
            Use::Lockers => &[(0, 5), (2, 3), (1, 2), (17, 2), (15, 1), (18, 1), (23, 3), (24, 1), (25, 2), (26, 1), (27, 1), (56, 1), (61, 1)],
            Use::FirstAid => &[(1, 4), (2, 5), (54, 4), (55, 4), (56, 4), (57, 1)],
            Use::Pumps => &[(11, 5), (7, 4), (6, 2), (12, 2), (3, 2)],
            Use::Passage => &[(5, 3), (3, 3), (13, 1), (19, 1)],
            Use::Gate => &[(3, 2), (4, 2)],
            Use::Living => &[(17, 3), (16, 2), (15, 2), (18, 1), (60, 1), (61, 2)],
        }
    }

    pub fn deals(self, dice: &mut Rng) -> u8 {
        let all = self.holds();
        let mut at = dice.below(all.iter().map(|w| w.1).sum());
        for (ware, often) in all {
            if at < *often {
                return *ware;
            }
            at -= often;
        }
        all[0].0
    }

    /// What stands along its walls to be searched.
    pub fn furniture(self) -> Chest {
        match self {
            Use::Office | Use::FirstAid | Use::Canteen | Use::Living => Chest::Cabinet,
            Use::Workshop | Use::Pumps => Chest::Tools,
            Use::Lockers => Chest::Locker,
            _ => Chest::Crate,
        }
    }
}

/// Something that is searched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chest {
    Crate,
    Tools,
    Cabinet,
    Locker,
}

impl Chest {
    /// How broad, deep and high it is.
    pub fn size(self) -> [f32; 3] {
        match self {
            Chest::Crate => [1.2, 0.7, 0.8],
            Chest::Tools => [0.9, 0.5, 1.0],
            Chest::Cabinet => [0.9, 0.45, 1.4],
            Chest::Locker => [0.7, 0.5, 1.9],
        }
    }

    pub fn paint(self) -> [f32; 3] {
        match self {
            Chest::Crate => [142.0, 116.0, 74.0],
            Chest::Tools => [172.0, 52.0, 42.0],
            Chest::Cabinet => [104.0, 126.0, 140.0],
            Chest::Locker => [82.0, 110.0, 92.0],
        }
    }

    /// Steps until it is open, and for every thing that is found in it.
    pub fn takes(self) -> (u32, u32) {
        match self {
            Chest::Crate => (36, 24),
            Chest::Tools => (24, 30),
            Chest::Cabinet => (24, 24),
            Chest::Locker => (30, 18),
        }
    }

    /// At least and at most so many things are in it.
    pub fn holds(self) -> (u32, u32) {
        match self {
            Chest::Locker => (0, 2),
            _ => (1, 3),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bag::{ACROSS, DOWN, MOST_KG};
    use super::*;

    #[test]
    fn every_line_of_the_table_can_be_carried_and_lies_somewhere() {
        for (n, w) in WARES.iter().enumerate() {
            assert!(w.worth > 0 && w.worth < 1000 && w.kg > 0.0 && w.kg < MOST_KG / 2.0, "{}", w.name);
            assert!(w.cells[0] >= w.cells[1] && w.cells[1] > 0 && w.cells[0] <= ACROSS && w.cells[1] <= DOWN, "{}", w.name);
            // A key lies in one place of every raid, wherever that is (raid.rs).
            // Guns, parts and what is worn people bring along as well.
            if matches!(w.sort, Sort::Key | Sort::Gun(_) | Sort::Part { .. } | Sort::Armour { .. }) {
                continue;
            }
            // Those for other guns lie where the one for the first does (raid.rs).
            let n = if let Sort::Rounds(code) = w.sort { assert_eq!(carton(code % 3, code / 3) as usize, n); carton(code % 3, 0) as usize } else { n };
            let rooms = [Use::Hall, Use::Stores, Use::Strongroom, Use::Workshop, Use::Office, Use::Canteen, Use::Lockers, Use::FirstAid, Use::Pumps, Use::Passage, Use::Gate];
            assert!(rooms.iter().any(|r| r.holds().iter().any(|h| h.0 == n as u8)), "{} lies nowhere", w.name);
        }
        assert_eq!((of(CARTON).sort, of(MEDKIT).sort), (Sort::Rounds(0), Sort::Medical { heals: true }));
    }

    #[test]
    fn a_room_deals_what_belongs_there() {
        let mut dice = Rng::new(5);
        let mut worth = |room: Use| (0..4000).map(|_| { let w = room.deals(&mut dice); assert!(room.holds().iter().any(|h| h.0 == w)); of(w).worth }).sum::<u32>() / 4000;
        let (office, hall, aid) = (worth(Use::Office), worth(Use::Hall), worth(Use::FirstAid));
        assert!(office > 3 * hall && aid > 40, "office {office}, hall {hall}, first aid {aid}");
    }
}
