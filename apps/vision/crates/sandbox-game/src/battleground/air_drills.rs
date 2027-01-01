//! What a drone is worth to one who plays from the ground: one against one, and one against two, in the open among houses, rocks and trees, 40 to 90 metres
//! apart. Neither sees the other when it begins; each has heard a shot of the other, so both know that somebody is there, and roughly where, and the others
//! come. Three answers are set beside each other from the same places: without a drone, with one, and with one that does not know how far anything is.
//!
//! The player is told who is to be seen from where he looks (and from where his drone looks), what the ways are and what sounds. What stands where he is not
//! told: that he knows by his own two looks and by the depth of the drone. In the count that is to be quick the drone measures with a ruler, the truth with
//! errors as large as its matched pictures have ([`super::drone_depth::by_a_ruler`]); that is said wherever such a number stands.

use super::drone::LASTS;
use super::senses::Numb;
use super::survivor::from_above::{Did, Eyes, Rules};
use super::survivor::{play_on, Survivor, Told};
use super::world::{Battle, LootKind, Solid, Zone};
use super::{BattleConfig, Level, SoundKind, StepInput, STEPS_PER_S};

/// What the player has with him.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum With {
    Nothing,
    Drone(Eyes, Rules),
    /// One that follows him; whether he takes its depth.
    Follower(bool),
}

/// Seconds a fight lasts at most.
pub const LASTS_S: u64 = 120;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Scouted {
    pub won: bool,
    pub alive: bool,
    /// He fired before anybody fired at him.
    pub first: bool,
    /// Nobody was near enough to fire at: then it says nothing.
    pub met: bool,
    pub seconds: f32,
    pub taken: u32,
    pub lost_drone: bool,
    pub did: Did,
    /// Of one that followed him, as in cover_drills.rs.
    pub given_away: u32,
    pub drones_lost: u32,
    pub glances: super::survivor::by_his_drone::Did,
    /// When the first round came near him: how many degrees beside whoever fired he looked, how far off that was, and how old his knowledge from above was, in
    /// seconds (0: none).
    pub beside: Option<f32>,
    pub at_m: f32,
    pub old_s: f32,
    /// How many metres beside the truth the drone had whom it saw, in the middle of all its looks.
    pub placed: Option<f32>,
    /// Seconds without the rifle in his hands while one of them had a line to him.
    pub bare_s: f32,
    /// How far his own reckoning is from where he truly stands at the end, in metres.
    pub strayed: f32,
}

pub fn rules(others: u32) -> BattleConfig {
    BattleConfig { size_m: 500.0, bots: others, bots_play: Level::High, like: false, streamed: false, graded: true, drones: true, ..BattleConfig::official_close() }
}

/// The place: both on dry ground, something solid about, and no look from one to the other. None: this island has no such place.
pub fn set(seed: u64, others: u32) -> Option<Battle> {
    set_by(seed, others, rules(others))
}

/// By all the rules of the field, with the camera on his chest.
pub fn field_rules(others: u32) -> BattleConfig {
    BattleConfig { size_m: 500.0, bots: others, bots_play: Level::High, like: false, detailed: std::env::var_os("PLAIN").is_none(), ..BattleConfig::field() }
}

pub fn set_by(seed: u64, others: u32, rules: BattleConfig) -> Option<Battle> {
    let mut b = Battle::new(seed ^ 0x6169_7262, rules);
    (b.config.like, b.goes_on, b.air) = (true, true, None);
    // Its rim has to be on the map, or the player asks the map for ever where it is.
    let whole = Zone { x: 250.0, z: 250.0, r: 235.0 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    b.loot.clear();
    b.lying.clear();
    b.cars.clear();
    let (me, them) = (0..3000).find_map(|_| {
        let p = (b.dice(70.0, 430.0), b.dice(70.0, 430.0));
        let stands = |p: (f32, f32)| b.free(p.0, p.1) && b.land.height(p.0, p.1) > 0.8 && b.houses.iter().all(|h| !(p.0 > h.lo[0] - 1.0 && p.0 < h.hi[0] + 1.0 && p.1 > h.lo[1] - 1.0 && p.1 < h.hi[1] + 1.0));
        let solid = b.blocks.iter().filter(|k| matches!(k.solid, Solid::Rock | Solid::Roof | Solid::Trunk) && ((k.lo[0] + k.hi[0]) / 2.0 - p.0).hypot((k.lo[1] + k.hi[1]) / 2.0 - p.1) < 30.0).count();
        if !stands(p) || solid < 3 {
            return None;
        }
        let way = b.dice(-3.1, 3.1);
        let all: Vec<(f32, f32)> = (0..others).map(|k| { let (far, way) = (b.dice(40.0, 90.0), way + if k == 0 { 0.0 } else { b.dice(0.25, 0.6) }); (p.0 + way.sin() * far, p.1 + way.cos() * far) }).collect();
        let eye = |p: (f32, f32), h: f32| [p.0, b.land.height(p.0, p.1) + h, p.1];
        let stands = |p: (f32, f32)| p.0 > 10.0 && p.1 > 10.0 && p.0 < 490.0 && p.1 < 490.0 && b.free(p.0, p.1) && b.land.height(p.0, p.1) > 0.8 && b.houses.iter().all(|h| !(p.0 > h.lo[0] - 1.0 && p.0 < h.hi[0] + 1.0 && p.1 > h.lo[1] - 1.0 && p.1 < h.hi[1] + 1.0));
        let hidden = |q: (f32, f32)| b.blocked(eye(p, 1.62), eye(q, 1.2)) && b.blocked(eye(q, 1.62), eye(p, 1.2));
        all.iter().all(|q| stands(*q) && hidden(*q)).then_some((p, all))
    })?;
    for (i, p) in std::iter::once(me).chain(them.iter().copied()).enumerate() {
        let to = if i == 0 { them[0] } else { me };
        // He looks somewhere, they come his way: to a place near him, not to him.
        let (yaw, goal) = (if i == 0 { b.dice(-3.1, 3.1) } else { (to.0 - p.0).atan2(to.1 - p.1) }, (to.0 + b.dice(-9.0, 9.0), to.1 + b.dice(-9.0, 9.0)));
        b.stand(i, p, 0);
        let goal_y = b.land.height(goal.0, goal.1);
        let f = &mut b.fighters[i];
        (f.yaw, f.pitch, f.armed, f.gun, f.mag, f.spare, f.medkits, f.goal, f.goal_y, f.side) = (yaw, 0.0, true, 0, 30, 90, 1, goal, goal_y, if i == 0 { 1 } else { 2 });
        f.puts(LootKind::Helmet, Some(super::armour::Kit::new(LootKind::Helmet, 2)));
        f.puts(LootKind::Vest, Some(super::armour::Kit::new(LootKind::Vest, 2)));
        if i > 0 {
            f.mind.habits = Level::High.habits();
        }
        f.stays_put();
    }
    // He has heard one of them, a second after it begins; they have not heard him.
    let at = b.fighters[1].chest();
    b.script.push((30, SoundKind::Shot, at));
    Some(b)
}

/// One of them. `each`: whoever wants to look on.
pub fn scouts(b: Battle, with: With, each: impl FnMut(&Battle, &Survivor)) -> Result<Scouted, String> {
    fights_on(b, with, true, each)
}

/// Somebody who stands unarmed where he is, behind something: what is thrown over that, or let fall on him, has to find him. None: no such place.
pub fn stands_there(seed: u64) -> Option<Battle> {
    let mut b = set(seed, 1)?;
    let f = &mut b.fighters[1];
    (f.armed, f.goal, f.goal_y) = (false, (f.x, f.z), f.y);
    Some(b)
}

/// `comes`: the others go on to where he is thought to be.
pub fn fights_on(b: Battle, with: With, comes: bool, each: impl FnMut(&Battle, &Survivor)) -> Result<Scouted, String> {
    runs(b, with, if comes { Foe::Comes } else { Foe::Stands }, each)
}

/// One who waits behind a house, a rock or a wall, armed and looking the way the player has to come: the next zone lies beyond him and the time is short.
/// None: no such place.
pub fn waits_there(seed: u64, rules: BattleConfig) -> Option<Battle> {
    let mut b = set_by(seed, 1, rules)?;
    let (me, him) = ((b.fighters[0].x, b.fighters[0].z), (b.fighters[1].x, b.fighters[1].z));
    let far = (him.0 - me.0).hypot(him.1 - me.1);
    let way = ((him.0 - me.0) / far, (him.1 - me.1) / far);
    b.next_zone = Zone { x: him.0 + way.0 * 32.0, z: him.1 + way.1 * 32.0, r: 24.0 };
    b.phase_left = 75 * STEPS_PER_S;
    b.fighters[1].yaw = (-way.0).atan2(-way.1);
    Some(b)
}

/// What the others do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foe {
    Comes,
    /// Unarmed, he does not stir.
    Stands,
    /// He keeps to his post and fights from there.
    Waits,
}

pub fn waits(b: Battle, with: With) -> Result<Scouted, String> {
    runs(b, with, Foe::Waits, |_, _| {})
}

fn runs(mut b: Battle, with: With, foe: Foe, mut each: impl FnMut(&Battle, &Survivor)) -> Result<Scouted, String> {
    let mut player = Survivor::of(&b.config);
    player.thinks = 2;
    player.is_followed(match with { With::Follower(sees) => Some(sees), _ => None });
    player.flies_by(match with { With::Nothing | With::Follower(_) => None, With::Drone(eyes, rules) => Some((eyes, rules)) });
    if with != With::Nothing {
        (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (1, LASTS);
    }
    let told = Told { people: true, things: true, ways: true, sounds: true };
    // His reckoning begins where he stands.
    player.behind.is_back_at([b.player().x, b.player().z]);
    let others = b.fighters.len();
    let mut mine = None::<u64>;
    let mut old = None::<f32>;
    let (mut bare_steps, post) = (0u64, ((b.fighters[1].x, b.fighters[1].z), b.fighters[1].y));
    let mut beside_him = Vec::new();
    while b.step < LASTS_S * u64::from(STEPS_PER_S) && b.player().alive && b.fighters[1..].iter().any(|f| f.alive) {
        let (was, until) = (b.step, b.step + 1);
        let stood: Vec<[f32; 2]> = b.fighters[1..].iter().map(|f| [f.x, f.z]).collect();
        let off = player.behind.stands_at();
        let off = [off[0] - b.player().x, off[1] - b.player().z];
        match foe {
            Foe::Stands => b.fighters[1].lets_him_stand(),
            Foe::Waits => (b.fighters[1].goal, b.fighters[1].goal_y) = (post.0, post.1),
            Foe::Comes => {}
        }
        // Without his rifle while one of them has a line to him.
        let bare = { let me = b.player(); (me.kit.pack.flies || me.kit.change > 0) && b.fighters[1..].iter().any(|f| f.alive && !b.blocked(f.eye(), me.chest())) };
        play_on(&mut b, &mut player, &mut Numb, until, told, std::env::var_os("BATTLE_TRACE").is_some())?;
        // Beside where he truly stood when the picture was taken, but for what the player's own reckoning is off.
        beside_him.extend(player.has_seen_from_above(was).iter().filter_map(|p| stood.iter().map(|s| (p[0] - off[0] - s[0]).hypot(p[1] - off[1] - s[1])).min_by(f32::total_cmp)));
        mine = mine.or(b.tally.first_shot);
        if !b.under_fire.is_empty() {
            old = old.or(Some(player.knows_from_above_for().unwrap_or(0.0)));
        }
        // They go on to where he is thought to be, as people do who have heard somebody.
        bare_steps += if bare { b.step - was } else { 0 };
        if foe == Foe::Comes && b.step / 240 != was / 240 {
            let (x, z) = (b.player().x, b.player().z);
            for i in 1..others {
                let goal = (x + b.dice(-9.0, 9.0), z + b.dice(-9.0, 9.0));
                let y = b.land.height(goal.0, goal.1);
                (b.fighters[i].goal, b.fighters[i].goal_y) = (goal, y);
            }
        }
        if std::env::var_os("BATTLE_BOX").is_some() {
            let (f, at) = (b.player(), player.behind.stands_at());
            eprintln!("[BATTLE BOX] t{} at {:.1},{:.1} takes itself to be at {:.1},{:.1} stance {} health {} box {} hands {} drones {:?} foe at {:.1},{:.1} his shots {:?} knows {:?}", b.step, f.x, f.z, at[0], at[1], f.stance, f.health, f.kit.pack.flies, f.kit.change, b.drones.iter().map(|d| (d.goes, d.health as i32)).collect::<Vec<_>>(), b.fighters[1].x, b.fighters[1].z, b.under_fire.iter().map(|u| (u.step, u.what)).collect::<Vec<_>>(), player.says_whom_it_knows());
        }
        each(&b, &player);
    }
    // At him, that is: they fire at his drone too.
    let theirs = b.under_fire.iter().map(|u| u.step).min();
    let me = b.player();
    let at = player.behind.stands_at();
    let left = b.fighters[1..].iter().filter(|f| f.alive).count();
    Ok(Scouted {
        won: left == 0 && me.alive,
        alive: me.alive,
        first: mine.is_some_and(|m| theirs.is_none_or(|t| m <= t)),
        met: mine.is_some() || theirs.is_some(),
        seconds: b.step as f32 / STEPS_PER_S as f32,
        taken: b.under_fire.iter().filter(|u| u.what == "hit").count() as u32,
        lost_drone: with != With::Nothing && me.alive && me.kit.pack.drone == 0 && !b.drones.iter().any(|d| d.by == 0 && d.is_whole()),
        did: player.box_did(),
        given_away: b.tally.given_away,
        drones_lost: b.tally.drones_lost,
        glances: player.followed_did(),
        beside: b.under_fire.first().map(|u| u.off.abs()),
        at_m: b.under_fire.first().map_or(0.0, |u| u.far),
        old_s: old.unwrap_or(0.0),
        placed: { beside_him.sort_by(f32::total_cmp); beside_him.get(beside_him.len() / 2).copied() },
        bare_s: bare_steps as f32 / STEPS_PER_S as f32,
        strayed: (at[0] - me.x).hypot(at[1] - me.z),
    })
}

/// For pictures and for measuring depth: by all rules of the field, a player with a drone behind something solid that stands 1.3 m before him, or before an
/// open door two metres off; nobody else is near.
pub fn set_for_pictures(seed: u64, dark: f32, door: bool) -> Battle {
    let mut b = Battle::new(seed, BattleConfig { size_m: 500.0, bots: 1, like: false, dark, ..BattleConfig::field() });
    (b.config.like, b.goes_on, b.air) = (true, true, None);
    let whole = Zone { x: 250.0, z: 250.0, r: 235.0 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    b.cars.clear();
    b.fighters[1].lets_him_stand();
    let free = |b: &Battle, p: (f32, f32)| p.0 > 30.0 && p.1 > 30.0 && p.0 < 470.0 && p.1 < 470.0 && b.free(p.0, p.1) && b.land.height(p.0, p.1) > 0.8;
    let mut found = None;
    if door {
        for d in 0..b.doors.len() {
            let (at, (out, _)) = (b.door_at(d), b.door_way(d));
            let p = (at[0] + out.sin() * 2.2, at[2] + out.cos() * 2.2);
            if free(&b, p) && (b.land.surface(p.0, p.1) - at[1]).abs() < 0.4 {
                b.sets_door(d, 1.0);
                found = Some((p, out + std::f32::consts::PI));
                if b.dice(0.0, 1.0) < 0.3 {
                    break;
                }
            }
        }
    } else {
        let all: Vec<([f32; 2], f32)> = b.blocks.iter().filter(|k| k.solid == Solid::Rock && k.hi[0] - k.lo[0] < 6.0).map(|k| ([(k.lo[0] + k.hi[0]) / 2.0, (k.lo[1] + k.hi[1]) / 2.0], (k.hi[0] - k.lo[0]).max(k.hi[1] - k.lo[1]) / 2.0)).collect();
        for _ in 0..4000 {
            let (m, r) = all[b.dice(0.0, all.len() as f32 - 0.01) as usize];
            let way = b.dice(-3.1, 3.1);
            let p = (m[0] - way.sin() * (r + 1.3), m[1] - way.cos() * (r + 1.3));
            let high = b.blocks.iter().find(|k| k.solid == Solid::Rock && (k.lo[0] + k.hi[0]) / 2.0 == m[0]).map_or(0.0, |k| k.y[1] - b.land.height(p.0, p.1));
            if free(&b, p) && (1.0..2.6).contains(&high) {
                found = Some((p, way));
                break;
            }
        }
    }
    let (p, yaw) = found.expect("the island has one");
    b.stand(1, if p.0 > 250.0 { (30.0, 30.0) } else { (470.0, 470.0) }, 0);
    b.fighters[1].lets_him_stand();
    b.stand(0, p, 0);
    let f = &mut b.fighters[0];
    (f.yaw, f.armed, f.mag, f.spare) = (yaw, true, 30, 90);
    (f.kit.pack.drone, f.kit.pack.left) = (1, LASTS);
    f.stays_put();
    b
}

/// How far his own reckoning is off after so many seconds of walking about, and how far when what he sees has been laid on the map of a drone that flew over him.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Strayed {
    pub before: f32,
    /// None: the two views said nothing plain.
    pub after: Option<f32>,
}

/// He stands somewhere and believes to stand `off` metres beside it. A drone has flown over, and he takes one pair of looks with a step aside each way he turns.
pub fn strays(seed: u64, off: f32, ruler: bool) -> Option<Strayed> {
    use super::cover_sense::{two_looks, Moved};
    use super::crossed_views::{lies_best, stands_about};
    use super::drone_depth::{by_a_ruler, by_flight, by_twins};
    use super::from_air::{picture, AirCam};
    use super::map_from_above::Above;
    let mut b = super::cover_drills::place(seed, BattleConfig { graded: true, ..BattleConfig::official_close() });
    (b.fighters[0].pitch, b.third) = (0.0, true);
    let start = (b.player().x, b.player().z);
    let mut map = Above::about([start.0, start.1]);
    let (y, yaw) = (b.land.surface(start.0, start.1), b.player().yaw);
    let mut last: Option<(crate::render::GameFrame, AirCam)> = None;
    for k in 0..6 {
        let aside = (k as f32 - 2.5) * 2.6;
        let at = [start.0 - yaw.sin() * 10.0 + yaw.cos() * aside, y + 17.0, start.1 - yaw.cos() * 10.0 - yaw.sin() * aside];
        let cam = AirCam { at, yaw, tilt: -0.75, focal: 512.0, tube: 0 };
        if ruler {
            map.learns(&by_a_ruler(&b, &cam, 2.6, seed ^ k), None, &[], [0.0; 2], k + 1);
            continue;
        }
        let frame = picture(&b, &cam);
        if let Some(d) = by_twins(&b, &cam, Some(&frame)) {
            map.learns(&d, Some(&frame), &[], [0.0; 2], k + 1);
        }
        if let Some(d) = last.as_ref().and_then(|(f, c)| by_flight((&frame, &cam), (f, c), 17.0)) {
            map.learns(&d, Some(&frame), &[], [0.0; 2], k + 1);
        }
        last = Some((frame, cam));
    }
    let way = b.dice(-3.1, 3.1);
    let beside = [off * way.sin(), off * way.cos()];
    let mut saw = Vec::new();
    let me = |b: &Battle| [b.player().x + beside[0], b.player().z + beside[1]];
    for turn in [0.0f32, 1.2, -1.2] {
        b.fighters[0].yaw = yaw + turn;
        let _ = b.act_unseen(&[StepInput::wait(8)]);
        let (before, from) = (b.frame(), (b.player().x, b.player().z));
        let _ = b.act_unseen(&[StepInput::hold(&["d"], 4)]);
        let after = b.frame();
        let came = (b.player().x - from.0).hypot(b.player().z - from.1);
        if let Ok(seen) = two_looks(&before, &after, Moved::Aside(came), &super::cover_drills::stood(&b)) {
            saw.extend(stands_about(&seen, me(&b), b.player().yaw));
        }
    }
    if std::env::var_os("SAY").is_some() {
        let kinds = |k| map.things.iter().filter(|t| t.kind == k).count();
        use super::map_from_above::Kind;
        println!("  {seed} saw {} points, on the map {} houses {} rocks {} trees; {:?} beside it {beside:.1?}", saw.len(), kinds(Kind::House), kinds(Kind::Rock), kinds(Kind::Tree), super::crossed_views::lies(&map, &saw, me(&b)));
    }
    (!saw.is_empty()).then(|| Strayed { before: off, after: lies_best(&map, &saw, me(&b)).map(|s| (beside[0] + s.by[0]).hypot(beside[1] + s.by[1])) })
}

#[cfg(test)]
mod tests {
    use super::super::BattleConfig;
    use super::*;

    #[test]
    fn neither_sees_the_other_when_it_begins_and_the_same_seed_is_the_same_place() {
        let mut found = 0;
        for seed in 981_101..981_105 {
            let Some(b) = set(seed, 2) else { continue };
            found += 1;
            let (me, one) = (b.fighters[0].eye(), b.fighters[1].chest());
            assert!(b.blocked(me, one));
            let far = (me[0] - one[0]).hypot(me[2] - one[2]);
            assert!((38.0..92.0).contains(&far), "{far}");
            let again = set(seed, 2).unwrap();
            assert_eq!((again.fighters[2].x, again.fighters[0].yaw), (b.fighters[2].x, b.fighters[0].yaw));
        }
        assert!(found >= 3, "{found}");
    }

    /// He takes the box for the shot he heard, and has both hands free again within ten seconds.
    #[test]
    fn with_a_drone_he_looks_and_puts_the_box_away_again() {
        let b = (981_101..).find_map(|s| set(s, 1)).unwrap();
        let (mut flew, mut longest, mut now) = (false, 0u64, 0u64);
        let s = scouts(b, With::Drone(Eyes::Ruler, Rules::Anywhere), |b, _| {
            now = if b.player().kit.pack.flies { now + 1 } else { 0 };
            (flew, longest) = (flew || now > 0, longest.max(now));
        }).unwrap();
        assert!(flew && s.did.flights > 0 && s.did.looks > 2, "{s:?}");
        assert!(s.did.s < 12.0 * s.did.flights as f32, "{s:?}");
    }

    #[test]
    fn without_one_in_the_bag_nobody_flies() {
        let b = (981_101..).find_map(|s| set(s, 1)).unwrap();
        let s = scouts(b, With::Nothing, |b, _| assert!(b.drones.is_empty())).unwrap();
        assert_eq!(s.did, Did::default());
    }

    #[test]
    fn where_the_rules_know_no_drones_the_player_has_no_thought_of_them() {
        assert!(Survivor::of(&BattleConfig { drones: false, ..rules(1) }).knows_from_above_for().is_none());
        assert_eq!(Survivor::of(&BattleConfig { drones: false, ..rules(1) }).box_did(), Did::default());
    }
}
