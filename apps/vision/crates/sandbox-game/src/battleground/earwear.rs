//! What is worn on the ears, by quality: cheap earpieces, wireless ones, and a good headset. The player hears it in the sound itself and nowhere else: small
//! sounds are made larger, large ones pressed down, a hiss lies under it, the two ears run into each other, it comes late and without its high part, each by
//! the table here. The bots have no wave to listen to: they hear as far and as wrongly as the same table says.
//!
//! Our own, and every number is assumed. On this island nobody speaks to anybody, so what wireless ones are best for, the voices of one's own side, is not here.

use std::collections::VecDeque;

use sandbox_world::rng::Rng;

use super::sound::{SoundKind, AUDIO_RATE};
use super::wear::EARS;
use super::world::Battle;

pub const CHEAP: u8 = 1;
pub const WIRELESS: u8 = 2;
/// Goes under no helmet of the third level.
pub const HEADSET: u8 = 3;

/// What one kind does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    /// How many times as large small sounds become, the wind among them.
    louder: f32,
    /// No sound becomes larger than this; what would is pressed down, and everything with it for as long.
    most: f32,
    hiss: f32,
    /// How much of the one ear is heard in the other.
    blurs: f32,
    late_s: f32,
    /// Above this pitch little is left.
    dull_hz: Option<f32>,
    /// Steps, loading and the like are heard so many times as far.
    farther: f32,
    /// And the side of a sound so many times as wrongly, by the bots.
    errs: f32,
}

const BARE: Grade = Grade { louder: 1.0, most: f32::INFINITY, hiss: 0.0, blurs: 0.0, late_s: 0.0, dull_hz: None, farther: 1.0, errs: 1.0 };
const GRADES: [Grade; 4] = [
    BARE,
    Grade { louder: 1.5, hiss: 0.006, blurs: 0.25, farther: 1.15, errs: 1.6, ..BARE },
    Grade { louder: 1.2, late_s: 0.04, dull_hz: Some(4500.0), farther: 1.1, errs: 1.2, ..BARE },
    // It makes every small sound larger, his own steps and breath too, and two microphones on a helmet tell the side worse than two ears.
    Grade { louder: 2.4, most: 0.3, blurs: 0.06, farther: 1.3, errs: 1.15, ..BARE },
];

pub fn grade(kind: u8) -> &'static Grade {
    &GRADES[kind as usize % GRADES.len()]
}

/// Faster than this his own steps are the largest of the small sounds; so much is left of how far others are heard through what makes them larger: no more
/// than with bare ears. With .62 and a side by a third more wrong who wore it lost, 47 of a hundred (+- 3, 2027-01-01): then nobody would put it on.
const RUNS: f32 = 3.0;
const OWN_STEPS_LEAVE: f32 = 0.77;

/// Sounds that nobody hears from afar with bare ears.
fn is_small(kind: SoundKind) -> bool {
    matches!(kind, SoundKind::Run | SoundKind::Walk | SoundKind::Reload | SoundKind::Pin | SoundKind::Door | SoundKind::Crack)
}

/// How many times as far a sound is heard with these on the ears.
pub fn farther(worn: u8, kind: SoundKind) -> f32 {
    if is_small(kind) { grade(worn).farther } else { 1.0 }
}

/// What sits between the island and the ears of the player.
#[derive(Clone, Debug)]
pub struct Earpiece {
    pub worn: u8,
    /// How large the sound is just now, for what presses it down.
    size: f32,
    late: VecDeque<[f32; 2]>,
    dull: [[f32; 2]; 2],
    dice: Rng,
}

impl Default for Earpiece {
    fn default() -> Self {
        Earpiece { worn: 0, size: 0.0, late: VecDeque::new(), dull: [[0.0; 2]; 2], dice: Rng::new(0x6869_7373) }
    }
}

impl Earpiece {
    pub(super) fn puts_on(&mut self, worn: u8) {
        if worn != self.worn {
            *self = Earpiece { worn, dice: self.dice.clone(), ..Earpiece::default() };
        }
    }

    /// One sample of both ears.
    pub(super) fn pass(&mut self, [l, r]: [f32; 2]) -> [f32; 2] {
        let g = grade(self.worn);
        // Up at once, down within a twentieth of a second.
        let size = l.abs().max(r.abs()) * g.louder;
        self.size = if size > self.size { size } else { self.size * (1.0 - 20.0 / AUDIO_RATE as f32) };
        let much = g.louder * (g.most / self.size.max(1e-6)).min(1.0);
        let mut both = [l * (1.0 - g.blurs) + r * g.blurs, r * (1.0 - g.blurs) + l * g.blurs].map(|v| v * much);
        if let Some(hz) = g.dull_hz {
            let k = 1.0 - (-std::f32::consts::TAU * hz / AUDIO_RATE as f32).exp();
            for (v, s) in both.iter_mut().zip(&mut self.dull) {
                s[0] += (*v - s[0]) * k;
                s[1] += (s[0] - s[1]) * k;
                *v = s[1];
            }
        }
        if g.hiss > 0.0 {
            both.iter_mut().for_each(|v| *v += self.dice.range_f32(-1.0, 1.0) * g.hiss);
        }
        if g.late_s > 0.0 {
            self.late.push_back(both);
            both = if self.late.len() > (g.late_s * AUDIO_RATE as f32) as usize { self.late.pop_front().unwrap_or_default() } else { [0.0; 2] };
        }
        both
    }
}

impl Battle {
    /// What the player hears is made of what he has on just now, and a headset comes off under a helmet that has no room for it.
    pub(super) fn ears_go_on(&mut self) {
        if !self.config.earwear {
            return;
        }
        for i in 0..self.fighters.len() {
            let f = &self.fighters[i];
            if f.alive && f.kit.gear.has[EARS] == HEADSET && f.is_tight() {
                self.takes_off(i, EARS);
            }
        }
        self.each_in_his_seat(|b, _| {
            let worn = b.player().kit.gear.has[EARS];
            b.mixer.worn.puts_on(worn);
        });
    }

    /// As far as a bot hears a sound that carries `reach` metres to bare ears of its level.
    pub(super) fn hears_from(&self, i: usize, kind: SoundKind, reach: f32) -> f32 {
        let worn = self.fighters[i].kit.gear.has[EARS];
        // The player has it in the sound itself; a bot has to be told: while he runs with a headset on he hears no farther than with bare ears.
        let own = if worn == HEADSET && is_small(kind) && self.goes(i).is_some_and(|g| g.1 > RUNS) { OWN_STEPS_LEAVE } else { 1.0 };
        reach * farther(worn, kind) * own
    }

    /// How much more wrongly than with bare ears it knows the side.
    pub(super) fn ears_err(&self, i: usize) -> f32 {
        grade(self.fighters[i].kit.gear.has[EARS]).errs
    }
}

#[cfg(test)]
mod tests {
    use super::super::armour::Kit;
    use super::super::kit::{Find, Want};
    use super::super::sound::Mixer;
    use super::super::wear::{tests::field, Item};
    use super::super::world::LootKind;
    use super::*;

    /// What comes to both ears of sounds made at these steps, apart; twenty steps of silence first.
    fn hears(worn: u8, makes: &[(u64, SoundKind, [f32; 3])]) -> [Vec<f32>; 2] {
        let mut m = Mixer::new(1, 0);
        m.worn.puts_on(worn);
        let mut out = Vec::new();
        for step in 1..=60 {
            for (_, kind, at) in makes.iter().filter(|s| s.0 == step) {
                m.make(*kind, 1, *at, step);
            }
            m.step(step, [0.0, 1.6, 0.0], 0.0, &|_| false, &mut out);
        }
        [0, 1].map(|e| out.iter().skip(e).step_by(2).map(|v| f32::from(*v) / 32_768.0).collect())
    }

    /// What one more sound at step 32 adds to the right ear from there on. Without it, it is made where nobody hears it: every sound throws a die.
    fn adds(worn: u8, others: &[(u64, SoundKind, [f32; 3])], kind: SoundKind, at: [f32; 3]) -> Vec<f32> {
        let of = |at: [f32; 3]| hears(worn, &[others, &[(32, kind, at)]].concat());
        let (with, without) = (of(at), of([5000.0, 0.0, 0.0]));
        with[1][21_000..].iter().zip(&without[1][21_000..]).map(|(a, b)| a - b).collect()
    }

    fn size(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    const QUIET: std::ops::Range<usize> = 4000..20_000;
    const AFTER: std::ops::Range<usize> = 21_000..30_000;

    #[test]
    fn a_bot_that_runs_with_a_headset_hears_no_farther_than_with_bare_ears() {
        let mut b = field(0.0);
        b.fighters[1].alive = true;
        let reach = |b: &Battle| b.hears_from(1, SoundKind::Run, 40.0);
        b.stand(1, (200.0, 110.0), 0);
        let bare = reach(&b);
        b.fighters[1].kit.gear.has[EARS] = HEADSET;
        let stands = reach(&b);
        // It ran five metres a second for some steps.
        for k in 0..8u64 {
            let (x, z, step) = (200.0 + k as f32 * 5.0 / 30.0, 110.0, b.step);
            let f = &mut b.fighters[1];
            (f.x, f.z, f.moving) = (x, z, true);
            f.trail[((step + k) % f.trail.len() as u64) as usize] = (x, z);
        }
        b.step += 7;
        assert!(b.goes(1).is_some_and(|g| g.1 > 3.0), "{:?}", b.goes(1));
        assert!(stands > bare * 1.25 && reach(&b) < bare * 1.01, "{bare} {stands} {}", reach(&b));
    }

    #[test]
    fn a_step_is_larger_through_all_and_most_through_the_headset() {
        let step = |worn: u8| size(&hears(worn, &[(20, SoundKind::Run, [6.0, 0.0, 6.0])])[1][AFTER]);
        let all = [0, CHEAP, WIRELESS, HEADSET].map(step);
        assert!(all[HEADSET as usize] > 1.8 * all[0] && all[CHEAP as usize] > 1.1 * all[0] && all[HEADSET as usize] > all[CHEAP as usize], "{all:?}");
    }

    #[test]
    fn a_shot_is_pressed_down_by_the_headset_alone_and_a_step_in_it_is_not_drowned() {
        let top = |worn: u8| hears(worn, &[(20, SoundKind::Shot, [2.0, 1.6, 2.0])])[1].iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(top(HEADSET) < 0.32 && top(0) > 0.5 && top(CHEAP) > 0.5, "{} {} {}", top(0), top(CHEAP), top(HEADSET));
        // By how much a step a quarter of a second after a shot stands out of what the shot leaves.
        let stands_out = |worn: u8| {
            size(&adds(worn, &[(20, SoundKind::Shot, [2.0, 1.6, 2.0])], SoundKind::Run, [6.0, 0.0, 6.0])[12_000..17_000])
        };
        assert!(stands_out(HEADSET) > 1.5 * stands_out(0), "{} {}", stands_out(HEADSET), stands_out(0));
    }

    #[test]
    fn cheap_ones_hiss_and_make_two_ears_one_and_wireless_ones_are_late_and_dull() {
        let still = |worn: u8| size(&hears(worn, &[])[0][QUIET]);
        assert!(still(CHEAP) > 2.0 * still(0) && still(WIRELESS) < 1.3 * still(0) && still(HEADSET) > 2.0 * still(0), "the wind is louder too");
        let side = |worn: u8| { let [l, r] = hears(worn, &[(20, SoundKind::Shot, [20.0, 1.6, 0.0])]); size(&r[AFTER]) / size(&l[AFTER]) };
        assert!(side(0) > 2.0 && side(CHEAP) < 0.75 * side(0) && (0.85..0.98).contains(&(side(HEADSET) / side(0))), "{} {} {}", side(0), side(CHEAP), side(HEADSET));
        let begins = |worn: u8| hears(worn, &[(20, SoundKind::Shot, [20.0, 1.6, 0.0])])[1].iter().position(|v| v.abs() > 0.05).unwrap() as f32 / AUDIO_RATE as f32;
        assert!((begins(WIRELESS) - begins(0) - 0.04).abs() < 0.003 && begins(CHEAP) == begins(0));
        let sharp = |worn: u8| { let v = &hears(worn, &[(20, SoundKind::Pin, [2.0, 1.6, 2.0])])[1][AFTER]; v.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>().sqrt() / size(v) };
        assert!(sharp(WIRELESS) < 0.9 * sharp(0), "{} {}", sharp(WIRELESS), sharp(0));
    }

    #[test]
    fn what_no_bare_ear_hears_is_heard_through_them_by_the_player_and_by_a_bot() {
        let run = |worn: u8, far: f32| size(&adds(worn, &[], SoundKind::Run, [far, 0.0, 0.0]));
        assert!(run(0, 62.0) == 0.0 && run(HEADSET, 62.0) > 0.0 && run(HEADSET, 80.0) == 0.0);
        // The bot of the best level hears feet at 45 m.
        let turns = |worn: u8, far: f32| {
            let mut b = field(0.0);
            b.config.bots_play = super::super::Level::High;
            (b.fighters[1].alive, b.fighters[1].mind.level, b.fighters[1].yaw) = (true, super::super::Level::High, 0.0);
            b.fighters[1].kit.gear.has[EARS] = worn;
            let (x, z) = (b.fighters[1].x, b.fighters[1].z);
            // It stands: who runs with a headset on hears himself.
            b.fighters[1].goal = (x, z);
            b.sound(SoundKind::Run, 0, [x, 0.0, z - far]);
            (0..6).for_each(|_| b.advance(&super::super::StepInput::wait(1)));
            b.fighters[1].mind.known.is_some()
        };
        assert!(turns(0, 40.0) && !turns(0, 52.0) && turns(HEADSET, 52.0) && !turns(HEADSET, 62.0));
    }

    #[test]
    fn a_bot_errs_more_about_the_side_with_cheap_ones() {
        let errs = |worn: u8| (0..60u64).map(|seed| {
            let mut b = field(0.0);
            b.other_dice(seed);
            (b.fighters[1].alive, b.fighters[1].mind.level, b.fighters[1].yaw) = (true, super::super::Level::High, 0.0);
            b.fighters[1].kit.gear.has[EARS] = worn;
            let (x, z) = (b.fighters[1].x, b.fighters[1].z);
            b.sound(SoundKind::Run, 0, [x, 0.0, z - 30.0]);
            (0..6).for_each(|_| b.advance(&super::super::StepInput::wait(1)));
            let at = b.fighters[1].mind.known.expect("it heard him").at;
            super::super::world::turn_between(std::f32::consts::PI, (at.0 - x).atan2(at.1 - z)).abs()
        }).sum::<f32>() / 60.0;
        let (bare, cheap, headset) = (errs(0), errs(CHEAP), errs(HEADSET));
        assert!(cheap > 1.4 * bare && headset > 1.05 * bare && headset < cheap, "{bare} {cheap} {headset}");
    }

    #[test]
    fn a_headset_goes_under_no_helmet_of_the_third_level() {
        let mut b = field(0.0);
        let headset = Item::new(EARS, HEADSET);
        b.fighters[0].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, 2)));
        assert_eq!(b.holds(0).wants(&Find::Wear(headset)), Want::Take);
        assert!(b.wears(0, headset));
        b.ears_go_on();
        assert!(b.player().kit.gear.has[EARS] == HEADSET && b.mixer.worn.worn == HEADSET);
        b.fighters[0].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, 3)));
        b.ears_go_on();
        assert!(b.player().kit.gear.has[EARS] == 0 && b.mixer.worn.worn == 0 && b.lying.iter().any(|l| l.what == Find::Wear(headset)));
        assert_eq!(b.holds(0).wants(&Find::Wear(headset)), Want::Leave);
        assert_eq!(b.holds(0).wants(&Find::Wear(Item { kind: WIRELESS, ..headset })), Want::Take);
    }
}
