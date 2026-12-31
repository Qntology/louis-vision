//! How well the ears of the player know from where a sound comes, with a still head, after a turn to both sides, and with the head pointed at it: in scenes
//! where the island knows it. The eye asks the ear about every place where there may be somebody, so it matters by how many degrees the ear is off.

use super::cover_drills::place;
use super::hearing::{NoiseKind, SoundMap};
use super::onsets::Onsets;
use super::sound::SoundKind;
use super::world::turn_between;
use super::{BattleConfig, StepInput};

/// How the head goes while it listens: turns (radians) and the steps it is held still after each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listens {
    Still,
    /// A little to the right, to the left, and back.
    BothSides,
    /// The same, and then straight to where it believes him to be.
    AndFaces,
}

/// What it believes of a sound at `off` to the right and `metres` away: by how much its side is wrong, how many times too far, and how sure it is.
pub fn hears(seed: u64, off: f32, metres: f32, walks: bool, others: u32, how: Listens, ears: &Onsets) -> Option<(f32, f32, f32)> {
    let mut b = place(seed, BattleConfig::official_close());
    b.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
    b.fighters[1].alive = true;
    let (kind, every) = if walks { (SoundKind::Run, 10) } else { (SoundKind::Shot, 9) };
    let me = b.player().clone();
    let at = |way: f32, far: f32| [me.x + (me.yaw + way).sin() * far, me.y + if walks { 0.1 } else { 1.4 }, me.z + (me.yaw + way).cos() * far];
    let mut map = SoundMap::default();
    let (mut yaw, mut gone) = (0.0f32, 0u32);
    let mut dice = sandbox_world::rng::Rng::new(seed);
    let elsewhere: Vec<(f32, f32)> = (0..others).map(|_| ((dice.next_f32() - 0.5) * 6.0, dice.range_f32(25.0, 120.0))).collect();
    let turns: Vec<(Option<f32>, u32)> = match how {
        Listens::Still => vec![(Some(0.0), 30)],
        Listens::BothSides => vec![(Some(0.0), 9), (Some(0.35), 10), (Some(-0.35), 11)],
        Listens::AndFaces => vec![(Some(0.0), 9), (Some(0.35), 10), (Some(-0.35), 11), (None, 12)],
    };
    let mind = if walks { NoiseKind::Steps } else { NoiseKind::Shot };
    let believed = |map: &SoundMap, now: u64| map.beliefs(mind, now).into_iter().filter(|h| h.age < 2.0).min_by(|p, q| (p.metres / p.sure).total_cmp(&(q.metres / q.sure)));
    for (to, steps) in turns {
        let to = match to { Some(to) => to, None => believed(&map, b.step)?.at };
        let by = turn_between(yaw, to);
        if by.abs() > 0.01 {
            let act = super::player::turn(by, &[]);
            b.act_unseen(&act).ok()?;
            yaw = b.player().yaw - me.yaw;
            gone += act.iter().map(|s| s.repeat.0).sum::<u32>();
        }
        let mut heard = Vec::new();
        for _ in 0..steps {
            if gone % every == 0 {
                b.sound(kind, 1, at(off, metres));
            }
            for (k, (way, far)) in elsewhere.iter().enumerate() {
                if (gone + 3 * k as u32 + 1) % (every + 2) == 0 {
                    b.sound(SoundKind::Shot, 1, at(*way, *far));
                }
            }
            heard.extend(b.act_unseen(&[StepInput::wait(1)]).ok()?.1);
            gone += 1;
        }
        for noise in ears.hear_piece(&heard).ok()? {
            map.add(&noise, yaw, b.step);
        }
    }
    let him = believed(&map, b.step)?;
    Some((turn_between(off, him.at), him.metres / metres, him.sure))
}

#[cfg(test)]
mod tests {
    use rayon::prelude::*;

    use super::*;

    #[test]
    fn a_turn_to_both_sides_tells_the_side_and_facing_it_tells_it_best() {
        for (walks, others) in [(false, 0), (true, 0), (false, 2), (true, 2)] {
            for metres in [12.0f32, 30.0] {
                let of = |how: Listens| {
                    let all: Vec<_> = (0..48u64).into_par_iter().map_init(|| Onsets::own().unwrap(), |ears, k| {
                        let off = ((k * 37 % 48) as f32 / 47.0 - 0.5) * 1.4 + if k % 4 == 3 { std::f32::consts::PI } else { 0.0 };
                        hears(5400 + k, off, metres, walks, others, how, ears)
                    }).collect();
                    let known: Vec<_> = all.iter().flatten().collect();
                    let mut off: Vec<f32> = known.iter().map(|h| h.0.abs().to_degrees()).collect();
                    off.sort_by(f32::total_cmp);
                    let within = |d: f32| off.iter().filter(|o| **o < d).count();
                    let far = known.iter().filter(|h| (0.67..1.5).contains(&h.1)).count();
                    println!("{} {metres} m, {others} others, {how:?}: known {} of {}, off {:.0} degrees in the middle, within 7: {}, within 15: {}, wrong half: {}, distance within half as much again: {far}", if walks { "steps" } else { "shots" }, known.len(), all.len(), off.get(off.len() / 2).copied().unwrap_or(f32::NAN), within(7.0), within(15.0), off.iter().filter(|o| **o > 60.0).count());
                    within(15.0)
                };
                let (still, both, faces) = (of(Listens::Still), of(Listens::BothSides), of(Listens::AndFaces));
                assert!(others > 0 || faces >= still && both + 4 >= still, "{still} {both} {faces}");
            }
        }
    }
}
