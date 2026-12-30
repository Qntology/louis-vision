//! What armour (armour.rs) and kicks (kicks.rs) are worth: a player told where people are against one bot, each in armour of a level; and one bot at a shut door
//! with another right behind it. On the same seeds with and without.

use super::armour::Kit;
use super::bots::Known;
use super::drills::{place_player, set_duel};
use super::gun_drills::ground;
use super::senses::Numb;
use super::survivor::{play_on, Survivor, Told};
use super::world::{turn_between, Battle, LootKind};
use super::{BattleConfig, Level, StepInput};

const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };

/// Puts a new helmet and vest of a level on somebody, or none.
pub fn dresses(b: &mut Battle, i: usize, level: Option<u8>) {
    for kind in [LootKind::Helmet, LootKind::Vest] {
        b.fighters[i].puts(kind, level.map(|l| Kit::new(kind, l)));
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct DuelEnd {
    pub seed: u64,
    pub won: bool,
    pub lost: bool,
    pub seconds: f32,
    pub hits: u32,
}

/// The player against one bot, both with the first rifle; `mine` and `his`: the level of what they wear.
pub fn duel(seed: u64, config: BattleConfig, level: Level, mine: Option<u8>, his: Option<u8>) -> Result<DuelEnd, String> {
    let mut b = ground(seed ^ 0x6172_6d00, BattleConfig { bots_play: level, ..config }, 800.0);
    let at = place_player(&mut b)?;
    set_duel(&mut b, seed, at)?;
    dresses(&mut b, 0, mine);
    dresses(&mut b, 1, his);
    let mut player = Survivor::of(&b.config);
    player.thinks = 2;
    while b.step < 30 * 90 && b.fighters[1].alive && b.player().alive {
        let until = b.step + 30;
        play_on(&mut b, &mut player, &mut Numb, until, ALL, false)?;
    }
    let he = b.fighters[1].alive;
    Ok(DuelEnd { seed, won: !he && b.player().alive, lost: !b.player().alive, seconds: b.step as f32 / 30.0, hits: b.truth().hits })
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct DoorEnd {
    pub seed: u64,
    /// Whoever came in, and whoever waited behind the door.
    pub came: bool,
    pub waited: bool,
    pub kicked: bool,
    pub seconds: f32,
}

/// Two high bots with rifles, the one some metres before a shut door, the other so far behind it. Each knows that the other is there.
pub fn at_a_door(seed: u64, config: BattleConfig, behind_m: f32) -> Result<DoorEnd, String> {
    let mut b = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 2, bots_play: Level::High, like: false, ..config });
    (b.fighters[0].alive, b.goes_on) = (false, true);
    b.loot.clear();
    let (d, out) = b.a_door_to_kick(false).ok_or("no door")?;
    let at = b.door_at(d);
    let place = |far: f32| (at[0] + out.sin() * far, at[2] + out.cos() * far);
    // No two of them alike: how far off the one begins, how far beside the middle the other stands, and who looks up first.
    b.other_dice(seed);
    b.step += seed % 6;
    let (from, aside) = (b.dice(2.2, 4.4), b.dice(-0.35, 0.35));
    let place = move |far: f32| if far == -behind_m { (place(far).0 + out.cos() * aside, place(far).1 - out.sin() * aside) } else { place(far) };
    for (i, far, way) in [(1, from, out + std::f32::consts::PI), (2, -behind_m, out)] {
        b.stand(i, place(far), 0);
        let f = &mut b.fighters[i];
        f.y = if far < 0.0 { at[1] } else { f.y };
        (f.yaw, f.armed, f.mag, f.spare, f.goal, f.goal_y) = (way, true, 30, 90, place(-2.0), at[1]);
        f.stays_put();
    }
    // The one who comes means to: he does not wait for the other to show himself.
    b.fighters[1].mind.habits.waits = 0.0;
    let mut kicked = false;
    while b.step < 30 * 40 && b.fighters[1].alive && b.fighters[2].alive {
        if b.is_shut(d) {
            let step = b.step;
            b.fighters[1].mind.known = Some(Known { who: 2, at: place(-behind_m), step: step.saturating_sub(31), seen: false });
            b.fighters[2].mind.known = Some(Known { who: 1, at: place(2.0), step, seen: false });
            let f = &mut b.fighters[2];
            f.yaw += turn_between(f.yaw, out).clamp(-0.1, 0.1);
        }
        b.advance(&StepInput::wait(1));
        b.mixer.forget();
        kicked |= b.fighters[1].is_kicking();
    }
    Ok(DoorEnd { seed, came: b.fighters[1].alive, waited: b.fighters[2].alive, kicked, seconds: b.step as f32 / 30.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_better_the_vest_the_more_rounds_it_takes_and_a_drill_goes_the_same_way_again() {
        let config = BattleConfig::official_close();
        let rounds = |level: Option<u8>| {
            let mut b = ground(7, config, 600.0);
            b.clear_field();
            b.green = None;
            dresses(&mut b, 1, level);
            b.stand(0, (300.0, 200.0), 0);
            b.stand(1, (300.0, 220.0), 0);
            let (from, to) = (b.fighters[0].eye(), b.fighters[1].chest());
            let long = (0..3).map(|k| (to[k] - from[k]).powi(2)).sum::<f32>().sqrt();
            (1..20).find(|_| {
                b.bullets.push(super::super::real::Bullet::leaves(0, from, [0, 1, 2].map(|k| (to[k] - from[k]) / long), super::super::real::GUNS[0]));
                (0..6).for_each(|_| b.fly_bullets());
                !b.fighters[1].alive
            })
        };
        assert_eq!([None, Some(1), Some(2), Some(3)].map(rounds), [Some(3), Some(4), Some(5), Some(6)]);
        let once = || format!("{:?} {:?}", duel(3, config, Level::High, Some(2), Some(1)).unwrap(), at_a_door(3, config, 0.8).unwrap());
        assert_eq!(once(), once());
    }

    #[test]
    fn who_knows_somebody_behind_the_door_kicks_it_in() {
        let config = BattleConfig::official_close();
        let ends = |config: BattleConfig| (0..10).filter_map(|seed| at_a_door(seed, config, 0.8).ok()).collect::<Vec<_>>();
        let (with, without) = (ends(config), ends(BattleConfig { kicks_doors: false, ..config }));
        assert!(with.len() > 7 && with.iter().filter(|e| e.kicked).count() * 10 >= with.len() * 8, "{with:?}");
        assert!(without.iter().all(|e| !e.kicked));
    }
}
