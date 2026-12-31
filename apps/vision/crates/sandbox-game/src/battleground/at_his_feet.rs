//! Several things at somebody's feet, some of use to him and some not: the key, the sign, the bots and the player's own reading of the sign go by one order.

use super::armour::Kit as Armour;
use super::kit::{Find, Lying, Near, Parts, Piece, Want, COMPENSATOR, DOT, FOUR, MUZZLE, SIGHT, UPRIGHT};
use super::kit_signs;
use super::player::read_signs;
use super::senses::{Look, Numb, Sight, SightKind, WAYS};
use super::survivor::{play_on, Survivor, Told};
use super::world::{Loot, LootKind};
use super::{real, Battle, BattleConfig, Level, StepInput};

const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };
const M4: Piece = Piece { gun: 0, mag: 30, parts: Parts([0; 5]) };
const JUNK: Find = Find::Gun(Piece { gun: 0, mag: 0, parts: Parts([0; 5]) });

/// Two on a plain: the player, and a bot of the best kind who knows of nobody. Each has two bare guns and rounds enough.
fn plain() -> Battle {
    let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, like: false, bots_play: Level::High, ..BattleConfig::official_close() });
    (b.config.like, b.goes_on, b.green) = (true, true, None);
    b.clear_field();
    b.loot.clear();
    b.lying.clear();
    for (i, z) in [(0, 60.0), (1, 330.0)] {
        b.stand(i, (200.0, z), 0);
        let f = &mut b.fighters[i];
        (f.spare, f.yaw, f.pitch, f.kit.other, f.goal, f.goal_y) = (90, 0.0, 0.0, Some(M4), (200.0, z), f.y);
        f.takes_in_hand(M4);
        f.stays_put();
    }
    b
}

fn lies(b: &mut Battle, i: usize, ahead: f32, what: Find) {
    let f = &b.fighters[i];
    let at = [f.x, f.y, f.z + ahead];
    b.lying.push(Lying { what, at, taken: false });
}

fn thing(b: &mut Battle, i: usize, ahead: f32, kind: LootKind) {
    let f = &b.fighters[i];
    b.loot.push(Loot { kind, x: f.x, y: f.y, z: f.z + ahead, taken: false, gun: 0 });
}

fn worn_vest(b: &mut Battle, i: usize, ahead: f32) {
    b.fighters[i].puts(LootKind::Vest, Some(Armour::new(LootKind::Vest, 3)));
    let f = &b.fighters[i];
    let at = [f.x, f.y, f.z + ahead];
    b.lays_kit(LootKind::Vest, Armour::new(LootKind::Vest, 1), at);
}

fn press(b: &mut Battle, key: &str) {
    b.act_unseen(&[StepInput::hold(&[key], 1), StepInput::wait(1)]).unwrap();
}

/// A bot goes on for two seconds from where it has come to its goal.
fn wanders(b: &mut Battle, ahead: f32) {
    let f = &mut b.fighters[1];
    f.goal = (f.x, f.z + ahead);
    (0..60).for_each(|_| b.advance(&StepInput::wait(1)));
}

#[test]
fn what_nobody_wants_hides_nothing_from_the_key_and_the_sign() {
    let mut b = plain();
    lies(&mut b, 0, 0.3, JUNK);
    thing(&mut b, 0, 0.7, LootKind::Ammo);
    assert_eq!(b.nearest_find(), Some((Near::Loot(0), None)));
    let frame = b.frame();
    assert!(read_signs(&frame).can_pick && kit_signs::read(&frame).found.is_none());
    press(&mut b, "f");
    assert_eq!((b.player().spare, b.player().gun, b.loot[0].taken), (120, 0, true));
    // Only now the sign tells of the gun.
    assert_eq!(kit_signs::read(&b.frame()).found, Some(JUNK));
}

#[test]
fn a_bot_takes_what_it_came_for_past_what_it_does_not_want() {
    // Rounds behind a gun, a part behind a gun, and a gun behind a vest worth less than its own.
    let mut b = plain();
    b.fighters[1].spare = 0;
    lies(&mut b, 1, 0.3, JUNK);
    thing(&mut b, 1, 0.65, LootKind::Ammo);
    wanders(&mut b, 0.65);
    assert!(b.fighters[1].spare > 0, "the rounds lie there still");
    let mut b = plain();
    b.fighters[1].kit.other = None;
    worn_vest(&mut b, 1, 0.27);
    lies(&mut b, 1, 0.65, Find::Gun(M4));
    wanders(&mut b, 0.65);
    assert!(b.fighters[1].kit.other.is_some(), "the gun lies there still");
}

#[test]
fn behind_a_refused_vest_a_rifle_is_a_second_gun_and_a_scope_goes_on() {
    let mut b = plain();
    b.fighters[0].kit.other = None;
    worn_vest(&mut b, 0, 0.3);
    thing(&mut b, 0, 0.6, LootKind::Rifle);
    press(&mut b, "f");
    assert!(b.player().kit.other.is_some() && b.player().spare == 90, "{:?} {}", b.player().kit.other, b.player().spare);
    thing(&mut b, 0, 0.6, LootKind::Scope);
    press(&mut b, "f");
    assert_eq!(b.player().kit.parts.0[SIGHT], FOUR);
}

#[test]
fn the_sign_tells_of_a_part_and_not_of_the_refused_vest_before_it() {
    let mut b = plain();
    worn_vest(&mut b, 0, 0.3);
    let part = Find::Part { slot: MUZZLE as u8, kind: COMPENSATOR };
    lies(&mut b, 0, 0.8, part);
    let frame = b.frame();
    let signs = read_signs(&frame);
    assert!(signs.can_pick && !signs.worse && kit_signs::read(&frame).found == Some(part));
    b.lying.clear();
    let signs = read_signs(&b.frame());
    assert!(!signs.can_pick && signs.worse, "alone it is refused as before");
}

#[test]
fn before_a_shut_door_the_key_leaves_junk_alone_and_takes_what_is_wanted_first() {
    let mut b = Battle::new(7003, BattleConfig { size_m: 800.0, bots: 1, like: false, ..BattleConfig::official_close() });
    (b.config.like, b.goes_on, b.fighters[1].alive) = (true, true, false);
    let (d, out) = b.a_door_to_kick(false).expect("a door");
    let at = b.door_at(d);
    b.set_down(at[0] + 1.4 * out.sin(), at[2] + 1.4 * out.cos(), out + std::f32::consts::PI);
    b.lying.clear();
    let me = &mut b.fighters[0];
    (me.spare, me.kit.other) = (90, Some(M4));
    me.takes_in_hand(Piece { parts: Parts::default().with(SIGHT, DOT), ..M4 });
    lies(&mut b, 0, 0.0, JUNK);
    lies(&mut b, 0, 0.0, Find::Part { slot: SIGHT as u8, kind: DOT });
    b.fighters[0].kit.other = Some(Piece { parts: Parts::default().with(SIGHT, FOUR), ..M4 });
    lies(&mut b, 0, 0.0, Find::Part { slot: MUZZLE as u8, kind: COMPENSATOR });
    press(&mut b, "f");
    assert!(b.player().kit.parts.0[MUZZLE] == COMPENSATOR && b.is_shut(d) && !b.doors[d].opens, "what it wants comes first");
    let guns = (b.player().piece(), b.player().kit.other, b.lying.iter().filter(|l| !l.taken).count());
    // On the gun on its back it goes as well: that is not junk yet, and here there is no more of it.
    press(&mut b, "f");
    assert!(b.doors[d].opens);
    assert_eq!((b.player().piece(), b.player().kit.other, b.lying.iter().filter(|l| !l.taken).count()), guns);
}

#[test]
fn rounds_are_taken_out_of_a_gun_nobody_wants() {
    let mut b = plain();
    (b.fighters[0].mag, b.fighters[0].spare) = (0, 0);
    b.fighters[0].kit.other = Some(Piece { mag: 0, ..M4 });
    let there = Find::Gun(Piece { mag: 21, ..M4 });
    assert_eq!(b.holds(0).wants(&there), Want::Rounds);
    lies(&mut b, 0, 0.4, there);
    let mut hands = super::own_kit::Hands::of(&b.config);
    let frame = b.frame();
    hands.looks(&frame, &read_signs(&frame));
    assert_eq!(hands.picks().unwrap().0, Want::Rounds, "the player knows it by its screen");
    press(&mut b, "f");
    assert_eq!((b.player().spare, b.player().mag), (21, 0));
    // The gun lies there still and is empty: nobody comes back to it.
    let (_, what) = b.nearest_find().unwrap();
    assert!(what == Some(JUNK) && b.holds(0).wants(&JUNK) == Want::Leave);
    // Who has enough leaves them, and a rifle of a house gives its own once.
    b.fighters[0].spare = 90;
    assert_eq!(b.holds(0).wants(&there), Want::Leave);
    b.lying.clear();
    b.fighters[0].spare = 0;
    thing(&mut b, 0, 0.4, LootKind::Rifle);
    press(&mut b, "f");
    assert!(b.player().spare == real::GUNS[0].mag && b.loot[0].taken && b.nearest_find().unwrap().1 == Some(JUNK));
    // A bot without any goes for them.
    let mut b = plain();
    b.fighters[1].spare = 0;
    lies(&mut b, 1, 0.5, there);
    wanders(&mut b, 0.5);
    assert_eq!(b.fighters[1].spare, 21);
}

#[test]
fn the_better_gun_comes_back_into_the_hands() {
    let fitted = Piece { parts: Parts([DOT, COMPENSATOR, UPRIGHT, 0, 0]), ..M4 };
    let mut b = plain();
    for i in 0..2 {
        b.fighters[i].kit.other = Some(fitted);
    }
    (0..60).for_each(|_| b.advance(&StepInput::wait(1)));
    assert_eq!(b.fighters[1].kit.parts, fitted.parts, "the bot");
    let mut player = Survivor::of(&b.config);
    let until = b.step + 150;
    play_on(&mut b, &mut player, &mut Numb, until, ALL, false).unwrap();
    assert_eq!(b.player().kit.parts, fitted.parts, "the player");
    // An empty one stays where it is, and nobody changes for a little.
    let holds = |other: Piece| super::kit::Holds { hand: Some(M4), other: Some(other), spare: 90, two: true, ..Default::default() };
    assert!(holds(Piece { mag: 0, ..fitted }).rather_has_the_other(), "shot empty and put away it comes back and is loaded");
    assert!(!holds(M4).rather_has_the_other());
    // Without a round to spare those in the guns count, and it does not go to and fro.
    let last = |hand: Piece, other: Piece| super::kit::Holds { hand: Some(hand), other: Some(other), spare: 0, two: true, ..Default::default() }.rather_has_the_other();
    let (one, none) = (Piece { mag: 1, ..fitted }, Piece { mag: 0, ..M4 });
    assert!(!last(M4, one) && last(none, M4) && !last(M4, none) && !last(none, Piece { mag: 0, ..fitted }));
}

#[test]
fn it_changes_guns_by_how_far_the_ear_has_him_and_not_by_a_picture_that_cannot_say() {
    let mut b = plain();
    b.fighters[0].takes_in_hand(Piece { gun: 1, ..M4 });
    b.fighters[0].kit.other = Some(Piece { parts: Parts([FOUR, COMPENSATOR, UPRIGHT, 0, 0]), ..M4 });
    let frame = b.frame();
    let signs = read_signs(&frame);
    let looked = || { let mut hands = super::own_kit::Hands::of(&b.config); hands.looks(&frame, &signs); hands };
    assert!(looked().changes(None, 10).is_none() && looked().changes(Some(10.0), 10).is_none() && looked().changes(Some(150.0), 10) == Some("2"));
    // Somebody a little above the horizon, whom it does not hear: it shoots.
    let look = Look { sights: vec![Sight { kind: SightKind::Person, right: 0.0, up: 0.03 }], ways: vec![10.0; WAYS], ..Look::default() };
    let act = Survivor::of(&b.config).decide(&frame, &signs, &look);
    assert!(act.iter().any(|s| s.presses("0")) && !act.iter().any(|s| s.has("2")), "{act:?}");
}

#[test]
fn an_empty_gun_on_its_back_is_known_to_be_empty() {
    let mut b = plain();
    b.fighters[0].mag = 0;
    for (mag, key) in [(0, None), (12, Some("2"))] {
        b.fighters[0].kit.other = Some(Piece { mag, ..M4 });
        let mut hands = super::own_kit::Hands::of(&b.config);
        let frame = b.frame();
        hands.looks(&frame, &read_signs(&frame));
        assert_eq!(hands.changes(Some(8.0), 200), key, "{mag} rounds");
    }
}

#[test]
fn what_it_refuses_does_not_blind_it_to_the_rest() {
    // It stands before a sight it has already; a first aid kit lies some metres on, another way.
    let mut b = plain();
    lies(&mut b, 0, 0.4, JUNK);
    let f = &b.fighters[0];
    b.loot.push(Loot { kind: LootKind::Medkit, x: f.x + 3.5, y: f.y, z: f.z + 5.0, taken: false, gun: 0 });
    let mut player = Survivor::of(&b.config);
    let until = b.step + 150;
    play_on(&mut b, &mut player, &mut Numb, until, ALL, false).unwrap();
    assert!(b.player().medkits == 1, "at {:?} after {} steps, counts {:?}", (b.player().x, b.player().z), b.step, player.hands.counts);
}
