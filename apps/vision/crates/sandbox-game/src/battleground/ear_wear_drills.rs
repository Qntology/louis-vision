//! What the player's learned ears make of every kind of thing worn on them: a sound whose place the island knows, listened to with a small turn to both sides,
//! as the player does it. The ears were taught with nothing on them and are not taught here; this only says what that costs.

use super::cover_drills::place;
use super::ears::Ears;
use super::hearing::{Noise, NoiseKind, SoundMap};
use super::onsets::Onsets;
use super::sound::SoundKind;
use super::wear::EARS;
use super::world::turn_between;
use super::{BattleConfig, StepInput};

/// What sounds, and whether the player fires meanwhile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Case {
    pub kind: SoundKind,
    pub metres: f32,
    pub fires: bool,
}

/// What it believes: how far off its side is (radians) and how many times too far; None: it did not hear him.
#[derive(Clone, Copy, Debug, Default)]
pub struct Heard {
    pub it: Option<(f32, f32)>,
    /// It believes somebody more than a quarter of a turn from there, front for back not counted.
    pub nobody: bool,
}

/// Both nets, as the player asks them (island_eyes.rs).
pub fn both(ears: &(Ears, Onsets), audio: &[i16]) -> Vec<Noise> {
    let mut all = ears.1.hear_piece(audio).unwrap_or_default();
    all.extend(ears.0.hear_piece(audio).unwrap_or_default().into_iter().filter(|n| matches!(n.kind, NoiseKind::Reload | NoiseKind::Pin)));
    all
}

pub fn hears(seed: u64, worn: u8, case: Case, ears: &(Ears, Onsets)) -> Heard {
    let mut b = place(seed, BattleConfig { earwear: true, ..BattleConfig::official_close() });
    b.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
    b.fighters[1].alive = true;
    let far_off = b.fighters[1].clone();
    b.fighters[0].kit.gear.has[EARS] = worn;
    b.ears_go_on();
    let off = ((seed * 37 % 48) as f32 / 47.0 - 0.5) * 1.4 * if seed % 4 == 3 { 2.0 } else { 1.0 };
    let me = b.player().clone();
    let (high, every, mind) = match case.kind {
        SoundKind::Shot => (1.4, 9, NoiseKind::Shot),
        SoundKind::Reload => (1.2, 24, NoiseKind::Reload),
        _ => (0.1, 10, NoiseKind::Steps),
    };
    let at = [me.x + (me.yaw + off).sin() * case.metres, me.y + high, me.z + (me.yaw + off).cos() * case.metres];
    let (mut map, mut gone) = (SoundMap::default(), 0);
    for (turn, steps) in [(0.0, 12), (0.35, 12), (-0.70, 12)] {
        if turn != 0.0 {
            let act = super::player::turn(turn, &[]);
            gone += act.iter().map(|s| s.repeat.0).sum::<u32>();
            b.act_unseen(&act).expect("a lawful turn");
        }
        let mut audio = Vec::new();
        for k in 0..steps {
            if gone % every == 0 {
                b.sound(case.kind, 1, at);
            }
            // Its own shots, without the climb, so that the head stays where it is.
            if case.fires && k % 3 == 0 {
                let eye = b.player().eye();
                b.sound(SoundKind::Shot, 0, eye);
            }
            b.fighters[1] = far_off.clone();
            audio.extend(b.act_unseen(&[StepInput::wait(1)]).expect("a step").1);
            gone += 1;
        }
        for noise in both(ears, &audio) {
            map.add(&noise, b.player().yaw, b.step);
        }
    }
    let to = me.yaw + off;
    let all: Vec<_> = map.beliefs(mind, b.step).into_iter().filter(|h| h.age < 2.5).collect();
    // Front for back is what a still head cannot tell; here it has turned, so that counts as wrong.
    let him = all.iter().map(|h| (turn_between(to, h.at), h.metres / case.metres)).min_by(|p, q| p.0.abs().total_cmp(&q.0.abs()));
    Heard { it: him.filter(|h| h.0.abs() < std::f32::consts::FRAC_PI_4), nobody: him.is_some_and(|h| h.0.abs() >= std::f32::consts::FRAC_PI_4) }
}

/// Of so many seeds: how often it knows him, how often it only knows somebody elsewhere, the middle error of the side in degrees, and of the distance in times.
pub fn table(first: u64, seeds: u64, worn: u8, case: Case) -> (u32, u32, f32, f32) {
    use rayon::prelude::*;
    let all: Vec<Heard> = (first..first + seeds).into_par_iter().map_init(|| (Ears::own().expect("inside the program"), Onsets::own().expect("inside the program")), |ears, s| hears(s, worn, case, ears)).collect();
    let mut off: Vec<f32> = all.iter().filter_map(|h| h.it).map(|h| h.0.abs().to_degrees()).collect();
    let mut far: Vec<f32> = all.iter().filter_map(|h| h.it).map(|h| h.1).collect();
    let middle = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); v.get(v.len() / 2).copied().unwrap_or(f32::NAN) };
    (off.len() as u32, all.iter().filter(|h| h.nobody).count() as u32, middle(&mut off), middle(&mut far))
}

#[cfg(test)]
mod tests {
    use super::super::earwear::{CHEAP, HEADSET, WIRELESS};
    use super::*;

    #[test]
    fn the_learned_ears_hear_through_every_kind_and_what_that_costs_is_written_down() {
        let case = Case { kind: SoundKind::Run, metres: 12.0, fires: false };
        let all = [0, CHEAP, WIRELESS, HEADSET].map(|worn| table(5400, 24, worn, case));
        println!("steps at 12 m, bare, cheap, wireless, headset: {all:?}");
        assert!(all[0].0 >= 16, "bare ears know him in {} of 24", all[0].0);
    }
}
