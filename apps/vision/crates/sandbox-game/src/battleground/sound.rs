//! What the player hears: every sound leaves its place, comes later the farther it is, reaches the two ears apart,
//! and is dull behind a wall, behind the head and from afar. All voices are made here from noise and tones.

use sandbox_world::rng::Rng;
use serde::Serialize;

use super::rooms::Way;
use super::STEPS_PER_S;

pub const AUDIO_RATE: u32 = 32_000;
const SPEED_OF_SOUND: f32 = 343.0;
const HEAD_R: f32 = 0.0875;
const VARIANTS: usize = 6;
/// A sound softer than this in the mix is not called heard.
const HEARD_LEVEL: f32 = 0.004;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    Shot,
    Run,
    Walk,
    Reload,
    /// The pin of a grenade.
    Pin,
    Blast,
    /// A pane that breaks.
    Glass,
    /// A door that is opened or shut, with the closer look.
    Door,
    /// A door that is kicked in, and a helmet or a vest that breaks.
    Kick,
    Crack,
    /// Somebody goes through what is in a crate or a locker, in a raid.
    Search,
    /// The four screws of a drone. Not among [`SoundKind::ALL`]: its voices come after all others, whose dice fall as they did.
    Rotor,
    /// Wire that rattles (barbed.rs). This and what follows are not among [`SoundKind::ALL`] either.
    Wire,
    /// A round that is pressed into a magazine (magazines.rs).
    Press,
    /// Somebody calls who is there, and somebody answers (asks.rs).
    Call,
    Answer,
}

/// Those whose voices come last of all.
const LATER: [SoundKind; 4] = [SoundKind::Wire, SoundKind::Press, SoundKind::Call, SoundKind::Answer];

/// What is under somebody's feet. Of soil and wood there were always voices; steel rings and is heard much farther.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Floor {
    #[default]
    Soil,
    Wood,
    Steel,
    Concrete,
    Tile,
    Asphalt,
    Grass,
    Leaves,
    Gravel,
    Sand,
    Mud,
    /// Water that stands on the ground or on a floor.
    Puddle,
}

/// What the rules of the field know beside the four of before, in the order of their voices.
pub const TREADS: [Floor; 8] = [Floor::Tile, Floor::Asphalt, Floor::Grass, Floor::Leaves, Floor::Gravel, Floor::Sand, Floor::Mud, Floor::Puddle];

impl Floor {
    /// How far steps on it carry, of what steps do. Assumed.
    pub fn carries(self) -> f32 {
        match self {
            Floor::Steel => 1.8,
            Floor::Puddle => 1.5,
            Floor::Gravel => 1.45,
            Floor::Leaves => 1.3,
            Floor::Tile => 1.15,
            Floor::Mud => 0.9,
            Floor::Grass => 0.7,
            Floor::Sand => 0.6,
            _ => 1.0,
        }
    }
}

impl SoundKind {
    pub const ALL: [SoundKind; 11] = [SoundKind::Shot, SoundKind::Run, SoundKind::Walk, SoundKind::Reload, SoundKind::Pin, SoundKind::Blast, SoundKind::Glass, SoundKind::Door, SoundKind::Kick, SoundKind::Crack, SoundKind::Search];

    /// Loudness at the source, the distance at which half is left, and the distance beyond which it is dropped.
    fn carries(self) -> (f32, f32, f32) {
        match self {
            SoundKind::Shot => (0.9, 22.0, 450.0),
            SoundKind::Run => (0.22, 5.0, 56.0),
            SoundKind::Walk => (0.12, 4.0, 23.0),
            SoundKind::Reload => (0.16, 4.0, 25.0),
            SoundKind::Pin => (0.15, 4.0, 22.0),
            SoundKind::Blast => (1.4, 40.0, 450.0),
            SoundKind::Glass => (0.4, 8.0, 90.0),
            SoundKind::Door => (0.17, 4.0, 28.0),
            SoundKind::Kick => (0.75, 14.0, 170.0),
            SoundKind::Crack => (0.3, 5.0, 40.0),
            SoundKind::Search => (0.15, 4.0, 24.0),
            SoundKind::Rotor => (0.11, 9.0, 95.0),
            SoundKind::Wire => (0.24, 5.0, 42.0),
            SoundKind::Press => (0.09, 2.5, 12.0),
            SoundKind::Call => (0.3, 7.0, 62.0),
            SoundKind::Answer => (0.26, 6.0, 52.0),
        }
    }
}

/// What really reached the ears, for scoring and teaching.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Heard {
    pub kind: SoundKind,
    /// What somebody stepped on, of steps.
    pub floor: Floor,
    /// The player's own sound.
    pub own: bool,
    /// Who made it.
    pub by: usize,
    /// Number of the sample at which it arrived.
    pub sample: u64,
    /// Radians to the right of straight ahead, where it really is.
    pub bearing: f32,
    /// Where it seems to come from: the door it comes out of, when it takes that way.
    pub seems: f32,
    /// How much higher it is than the ear, in metres.
    pub up: f32,
    /// How steeply it comes down to the ear, as the sine of the angle: what the outer ear can know.
    pub rises: f32,
    /// The same as a direction of the world, which a turn of the head does not change.
    pub world: f32,
    pub distance_m: f32,
    pub level: f32,
    pub behind_wall: bool,
}

#[derive(Clone, Debug)]
struct Made {
    kind: SoundKind,
    floor: Floor,
    by: usize,
    at: [f32; 3],
    step: u64,
    voice: usize,
    /// Gain and delay in samples of the left and the right ear, and how dull, at the end of the last step.
    was: Option<([f32; 2], [f32; 2], f32)>,
    told: bool,
    /// The way it takes, settled when it is made, and how much longer it is than from where it seems to come.
    way: Option<(Way, f32)>,
    /// What the filter of the outer ear remembers, for each ear.
    outer: [[f32; 4]; 2],
    /// How far it carries, of what such a sound does.
    carries: f32,
}

#[derive(Clone, Default)]
struct Voice {
    clear: Vec<f32>,
    dull: Vec<f32>,
    /// What walls make of it, apart for each ear.
    room: [Vec<f32>; 2],
}

#[derive(Clone)]
pub struct Mixer {
    /// How much a bang near by has taken of his hearing for now (shaken.rs).
    pub(super) deaf: f32,
    voices: std::sync::Arc<Vec<Voice>>,
    made: Vec<Made>,
    pub heard: Vec<Heard>,
    /// Whose ears these are: his own sounds are in his head.
    pub(super) own: usize,
    rng: Rng,
    wind: [f32; 2],
    gust: f32,
    /// What the player has on his ears (earwear.rs).
    pub(super) worn: super::earwear::Earpiece,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer { voices: Default::default(), made: Vec::new(), heard: Vec::new(), own: 0, rng: Rng::new(0), wind: [0.0; 2], gust: 0.0, worn: Default::default(), deaf: 0.0 }
    }
}

fn first_sample(step: u64) -> u64 {
    step * u64::from(AUDIO_RATE) / u64::from(STEPS_PER_S)
}

impl Mixer {
    pub fn new(seed: u64, family: u32) -> Self {
        // The voices are the same in every match of a family.
        static MADE: [std::sync::OnceLock<std::sync::Arc<Vec<Voice>>>; 2] = [const { std::sync::OnceLock::new() }; 2];
        let voices = MADE[usize::from(family != 0)].get_or_init(|| {
            let mut rng = Rng::new(0x766f_6963_6573 ^ u64::from(family) << 32);
            // Those of the later floors come last: the dice of all others fall as they did.
            let first = SoundKind::ALL.iter().flat_map(|k| (0..VARIANTS).map(move |n| (*k, n, Floor::Soil)));
            let floors = [Floor::Steel, Floor::Concrete].into_iter().flat_map(|f| [SoundKind::Run, SoundKind::Walk].into_iter().flat_map(move |k| (0..VARIANTS / 2).map(move |n| (k, n, f))));
            let rotors = (0..VARIANTS).map(|n| (SoundKind::Rotor, n, Floor::Soil));
            let treads = TREADS.into_iter().flat_map(|f| [SoundKind::Run, SoundKind::Walk].into_iter().flat_map(move |k| (0..VARIANTS / 2).map(move |n| (k, n, f))));
            std::sync::Arc::new(first.chain(floors).chain(rotors).chain(treads).chain(LATER.into_iter().flat_map(|k| (0..VARIANTS).map(move |n| (k, n, Floor::Soil)))).map(|(k, n, f)| voice(k, n, f, family, &mut rng)).collect())
        });
        Mixer { voices: voices.clone(), rng: Rng::new(seed ^ 0x6561_7273), ..Mixer::default() }
    }

    /// Nobody listens.
    pub(super) fn forget(&mut self) {
        self.made.clear();
        self.heard.clear();
    }

    pub fn make(&mut self, kind: SoundKind, by: usize, at: [f32; 3], step: u64) {
        self.make_with(kind, by, at, step, 0, Floor::Soil);
    }

    /// `gun`: which rifle, `floor`: what feet go on. Somebody's rifle sounds the same with every round, and so do his feet.
    pub fn make_with(&mut self, kind: SoundKind, by: usize, at: [f32; 3], step: u64, gun: u8, floor: Floor) {
        let his = (by as u64).wrapping_mul(2_654_435_761).wrapping_add(u64::from(gun) * 40_503) >> 3;
        let any = self.rng.below(VARIANTS as u32) as usize;
        let which = match kind {
            SoundKind::Shot => his as usize % VARIANTS,
            SoundKind::Run | SoundKind::Walk => his as usize % (VARIANTS / 2) + if floor == Floor::Wood { VARIANTS / 2 } else { 0 },
            _ => any,
        };
        let voice = match (floor, kind) {
            (f, SoundKind::Run | SoundKind::Walk) if TREADS.contains(&f) => {
                let k = TREADS.iter().position(|t| *t == f).expect("it is among them");
                SoundKind::ALL.len() * VARIANTS + 4 * (VARIANTS / 2) + VARIANTS + (2 * k + usize::from(kind == SoundKind::Walk)) * (VARIANTS / 2) + which % (VARIANTS / 2)
            }
            (_, k) if LATER.contains(&k) => {
                let n = LATER.iter().position(|l| *l == k).expect("it is among them");
                SoundKind::ALL.len() * VARIANTS + 4 * (VARIANTS / 2) + VARIANTS + 2 * TREADS.len() * (VARIANTS / 2) + n * VARIANTS + any
            }
            (_, SoundKind::Rotor) => SoundKind::ALL.len() * VARIANTS + 4 * (VARIANTS / 2) + any,
            (Floor::Steel | Floor::Concrete, SoundKind::Run | SoundKind::Walk) => SoundKind::ALL.len() * VARIANTS + (usize::from(floor == Floor::Concrete) * 2 + usize::from(kind == SoundKind::Walk)) * (VARIANTS / 2) + which,
            _ => SoundKind::ALL.iter().position(|k| *k == kind).unwrap_or(0) * VARIANTS + which,
        };
        self.made.push(Made { floor, kind, by, at, step, voice, was: None, told: false, way: None, outer: Default::default(), carries: floor.carries() });
    }

    /// The last one made is softer than others of its kind and not heard so far: a silenced shot.
    pub(super) fn last_carries(&mut self, part: f32) {
        if let Some(m) = self.made.last_mut() {
            m.carries = part;
        }
    }

    /// Adds the sound of step number `step` (from 1) to `out`, left and right in turn.
    pub fn step(&mut self, step: u64, ear: [f32; 3], yaw: f32, blocked: &dyn Fn([f32; 3]) -> bool, out: &mut Vec<i16>) {
        let way = |at: [f32; 3], _: f32| {
            let metres = ((at[0] - ear[0]).powi(2) + (at[1] - ear[1]).powi(2) + (at[2] - ear[2]).powi(2)).sqrt();
            let (left, dull) = if blocked(at) { (0.55, 0.5) } else { (1.0, 0.0) };
            Way { from: at, metres, left, dull, room: 0.0 }
        };
        self.step_through(step, ear, yaw, &way, out);
    }

    /// The same where a sound may take a way round: `way` tells it from its place and the distance at which half of it is left.
    pub fn step_through(&mut self, step: u64, ear: [f32; 3], yaw: f32, way: &dyn Fn([f32; 3], f32) -> Way, out: &mut Vec<i16>) {
        let (s0, s1) = (first_sample(step - 1), first_sample(step));
        let n = (s1 - s0) as usize;
        let mut mix = vec![[0.0f32; 2]; n];
        let (voices, heard, self_own, worn) = (&self.voices, &mut self.heard, self.own, self.worn.worn);
        let deaf = self.deaf;
        self.made.retain_mut(|m| {
            let (loud, half, reach) = m.kind.carries();
            let (loud, half, reach) = if m.carries != 1.0 { (loud * m.carries.sqrt(), half * m.carries.sqrt(), reach * m.carries) } else { (loud, half, reach) };
            let reach = reach * super::earwear::farther(worn, m.kind);
            let own = m.by == self_own;
            let to = |p: [f32; 3]| (p[0] - ear[0], p[1] - ear[1], p[2] - ear[2]);
            let long = |(x, y, z): (f32, f32, f32)| (x * x + y * y + z * z).sqrt();
            // Dropped before anybody asks which way it takes.
            if m.way.is_none() && long(to(m.at)) > reach {
                return false;
            }
            let (taken, more) = *m.way.get_or_insert_with(|| {
                let w = way(m.at, half);
                (if own { Way { from: m.at, left: 1.0, dull: 0.0, ..w } } else { w }, (w.metres - long(to(w.from))).max(0.0))
            });
            let (dx, dy, dz) = to(taken.from);
            let near = long((dx, dy, dz));
            let far = near + if own { 0.0 } else { more };
            let voice = &voices[m.voice];
            let start = first_sample(m.step.saturating_sub(1)) as f64;
            if far > reach || s0 as f64 > start + f64::from(reach / SPEED_OF_SOUND * AUDIO_RATE as f32) + voice.room[0].len() as f64 {
                return false;
            }
            let bearing = if own { 0.0 } else { super::world::turn_between(yaw, dx.atan2(dz)) };
            let side = if own { 0.0 } else { (bearing.sin() * dx.hypot(dz) / near.max(1e-3)).clamp(-1.0, 1.0) };
            let lag = HEAD_R / SPEED_OF_SOUND * (side.asin() + side) * AUDIO_RATE as f32;
            // The last fifth of the way it dies down, so that nothing stops at a line.
            let whole = loud * half / (half + far) * taken.left * ((reach - far) / (reach * 0.2)).clamp(0.0, 1.0) * (1.0 - 0.8 * deaf);
            let delay = far / SPEED_OF_SOUND * AUDIO_RATE as f32 + 16.0;
            let gain = [whole * (1.0 - 0.6 * side.max(0.0)), whole * (1.0 - 0.6 * (-side).max(0.0))];
            let late = [delay + lag / 2.0, delay - lag / 2.0];
            let behind = if own { 0.0 } else { (-bearing.cos()).max(0.0) * 0.35 };
            let dull = (far / reach * 0.8 + behind + taken.dull + 0.9 * deaf).min(1.0);
            // In a room its walls answer about as loud wherever one stands.
            let answers = 0.45 * taken.room * loud * half / (half + if taken.room > 0.9 { far.min(3.0) } else { far }) * taken.left.max(0.6);
            // The outer ear takes away a band that rises with the height of the sound: the only sign of above and below.
            let rises = if own { 0.0 } else { (dy / near.max(1e-3)).clamp(-1.0, 1.0) };
            let notch = notch(7_200.0 * (0.62 * rises).exp());
            let (g0, l0, d0) = m.was.replace((gain, late, dull)).unwrap_or((gain, late, dull));
            if !m.told && s1 as f64 >= start + f64::from(delay) {
                m.told = true;
                let level = whole * voice.clear.iter().fold(0.0f32, |a, v| a.max(v.abs()));
                if level > HEARD_LEVEL {
                    let (tx, ty, tz) = to(m.at);
                    let truly = if own { 0.0 } else { super::world::turn_between(yaw, tx.atan2(tz)) };
                    heard.push(Heard { kind: m.kind, floor: m.floor, own, by: m.by, sample: (start + f64::from(delay)) as u64, bearing: truly, seems: bearing, up: ty, rises, world: truly + yaw, distance_m: long((tx, ty, tz)), level, behind_wall: taken.left < 1.0 });
                }
            }
            for (i, both) in mix.iter_mut().enumerate() {
                let part = i as f32 / n as f32;
                let dull = d0 + (dull - d0) * part;
                for ear in 0..2 {
                    let late = l0[ear] + (late[ear] - l0[ear]) * part;
                    let at = (s0 as f64 + i as f64 - start) as f32 - late;
                    if at >= 0.0 && (at as usize) + 1 < voice.room[ear].len() {
                        let (k, rest) = (at as usize, at.fract());
                        let take = |v: &[f32]| if k + 1 < v.len() { v[k] + (v[k + 1] - v[k]) * rest } else { 0.0 };
                        let direct = (g0[ear] + (gain[ear] - g0[ear]) * part) * (take(&voice.clear) * (1.0 - dull) + take(&voice.dull) * dull);
                        let (b, a, s) = (notch.0, notch.1, &mut m.outer[ear]);
                        let y = b[0] * direct + b[1] * s[0] + b[2] * s[1] - a[0] * s[2] - a[1] * s[3];
                        *s = [direct, s[0], y, s[2]];
                        both[ear] += y + answers * take(&voice.room[ear]);
                    }
                }
            }
            true
        });
        // The wind, apart in each ear, so that silence is never exact.
        self.gust = (self.gust + self.rng.range_f32(-0.06, 0.06)).clamp(-0.5, 0.8);
        out.reserve(n * 2);
        for both in mix {
            let mut both = both;
            for (ear, v) in both.iter_mut().enumerate() {
                self.wind[ear] += (self.rng.range_f32(-1.0, 1.0) - self.wind[ear]) * 0.05;
                *v += self.wind[ear] * 0.012 * (1.0 + self.gust);
            }
            if worn > 0 {
                both = self.worn.pass(both);
            }
            out.extend(both.map(|v| (v.tanh() * 32_000.0) as i16));
        }
    }
}

fn low_pass(v: &[f32], hz: f32) -> Vec<f32> {
    let k = 1.0 - (-std::f32::consts::TAU * hz / AUDIO_RATE as f32).exp();
    let (mut a, mut b) = (0.0, 0.0);
    v.iter()
        .map(|x| {
            a += (x - a) * k;
            b += (a - b) * k;
            b
        })
        .collect()
}

/// Takes a band around `hz` away: what goes in now and the two before, what came out in the two before.
fn notch(hz: f32) -> ([f32; 3], [f32; 2]) {
    let w = std::f32::consts::TAU * hz.min(14_000.0) / AUDIO_RATE as f32;
    let (wide, cos) = (w.sin() / (2.0 * 1.6), w.cos());
    let deep = 0.25; // not all of it
    let all = 1.0 + wide;
    ([(1.0 + wide * deep) / all, -2.0 * cos / all, (1.0 - wide * deep) / all], [-2.0 * cos / all, (1.0 - wide) / all])
}

/// What a room of a few metres makes of a sound: a few answers of its walls, then more and more, dying down in a third of a second.
fn answers(clear: &[f32], rng: &mut Rng) -> Vec<f32> {
    let long = (AUDIO_RATE as f32 * 0.42) as usize;
    let taps: Vec<(usize, f32)> = (0..150)
        .map(|_| {
            let at = 0.006 + 0.4 * rng.next_f32().powf(1.4);
            ((at * AUDIO_RATE as f32) as usize, (-at / 0.11).exp() * if rng.below(2) == 0 { 0.22 } else { -0.22 })
        })
        .collect();
    let mut out = vec![0.0f32; clear.len() + long];
    for (at, much) in taps {
        for (o, c) in out[at..at + clear.len()].iter_mut().zip(clear) {
            *o += c * much;
        }
    }
    low_pass(&out, 5200.0)
}

/// A boot on one of [`TREADS`]. What gives way under it is heard longer than the blow: stalks that bend, stones that grind, water that is thrown aside.
fn tread(floor: Floor, runs: bool, noise: &[f32], n: usize, deep: f32, long: f32, rng: &mut Rng) -> Vec<f32> {
    use std::f32::consts::TAU;
    let hard = if runs { 1.0 } else { 0.7 };
    let at = |i: usize| i as f32 / AUDIO_RATE as f32;
    let toe = rng.range_f32(0.05, 0.075) * long;
    let hit = |t: f32, from: f32, wide: f32| if t < from { 0.0 } else { ((t - from) / 0.002).min(1.0) * (-(t - from) / (wide * long)).exp() };
    let band = |lo: f32, hi: f32| -> Vec<f32> { let (a, b) = (low_pass(noise, hi), low_pass(noise, lo)); a.iter().zip(&b).map(|(a, b)| a - b).collect() };
    let thud = low_pass(noise, 330.0 * deep);
    // So many small things break or strike, each at its moment, each with a pitch of its own.
    let mut grains = |many: usize, over: f32, lo: f32, hi: f32| -> Vec<(f32, f32, f32)> { (0..many).map(|_| (rng.next_f32().powf(1.5) * over * long, rng.range_f32(lo, hi) * deep, rng.range_f32(0.25, 1.0))).collect() };
    match floor {
        Floor::Tile => {
            // Harder and brighter than concrete, and the heel clicks.
            let (slap, hz) = (band(900.0 * deep, 6500.0 * deep), grains(2, 0.01, 1900.0, 2700.0));
            (0..n).map(|i| { let t = at(i); hard * (3.6 * thud[i] * (hit(t, 0.0, 0.014) + 0.5 * hit(t, toe, 0.012)) + 1.5 * slap[i] * (hit(t, 0.0, 0.005) + 0.7 * hit(t, toe, 0.004)) + 0.30 * hz.iter().map(|g| (TAU * g.1 * t).sin() * hit(t, 0.0, 0.010)).sum::<f32>()) }).collect()
        }
        Floor::Asphalt => {
            let slap = low_pass(noise, 2600.0 * deep);
            (0..n).map(|i| { let t = at(i); hard * (5.2 * thud[i] * (hit(t, 0.0, 0.022) + 0.6 * hit(t, toe, 0.018)) + 0.75 * slap[i] * (hit(t, 0.0, 0.010) + 0.8 * hit(t, toe, 0.009)) + 0.16 * slap[i] * hit(t, toe, 0.03)) }).collect()
        }
        Floor::Grass => {
            let swish = band(1700.0 * deep, 7000.0 * deep);
            (0..n).map(|i| { let t = at(i); hard * (3.6 * thud[i] * (hit(t, 0.0, 0.03) + 0.5 * hit(t, toe, 0.025)) + 0.75 * swish[i] * ((t / 0.03).min(1.0) * hit(t, 0.0, 0.05) + 0.7 * hit(t, toe, 0.035))) }).collect()
        }
        Floor::Leaves => {
            let (rustle, breaks) = (band(2200.0 * deep, 9500.0 * deep), grains(if runs { 26 } else { 18 }, 0.17, 2600.0, 7200.0));
            (0..n).map(|i| { let t = at(i); let crackle: f32 = breaks.iter().filter(|g| t >= g.0).map(|g| g.2 * (-(t - g.0) / 0.0016).exp()).sum(); hard * (2.6 * thud[i] * hit(t, 0.0, 0.028) + 1.25 * rustle[i] * (0.35 * hit(t, 0.0, 0.09) + crackle.min(1.6))) }).collect()
        }
        Floor::Gravel => {
            let (grind, stones) = (band(700.0 * deep, 5200.0 * deep), grains(if runs { 30 } else { 20 }, 0.16, 1100.0, 4200.0));
            (0..n).map(|i| { let t = at(i); let knocks: f32 = stones.iter().filter(|g| t >= g.0).map(|g| g.2 * (TAU * g.1 * (t - g.0)).sin() * (-(t - g.0) / 0.0032).exp()).sum(); hard * (3.0 * thud[i] * hit(t, 0.0, 0.024) + 0.62 * knocks + 1.0 * grind[i] * (hit(t, 0.0, 0.05) + 0.8 * hit(t, toe, 0.04))) }).collect()
        }
        Floor::Sand => {
            let soft = band(500.0 * deep, 2600.0 * deep);
            (0..n).map(|i| { let t = at(i); hard * (2.4 * thud[i] * hit(t, 0.0, 0.035) + 0.85 * soft[i] * ((t / 0.02).min(1.0) * hit(t, 0.0, 0.045) + 0.5 * hit(t, toe, 0.04))) }).collect()
        }
        Floor::Mud => {
            // It goes in with a slap and comes out with a smack: a tone that rises as the hole closes.
            let (wet, out) = (low_pass(noise, 1500.0 * deep), 0.13 * long);
            (0..n).map(|i| { let t = at(i); let s = (t - out).max(0.0); hard * (3.4 * thud[i] * hit(t, 0.0, 0.035) + 1.3 * wet[i] * hit(t, 0.0, 0.03) + 0.85 * (TAU * (230.0 + 2600.0 * s) * deep * s).sin() * hit(t, out, 0.028) + 1.2 * wet[i] * hit(t, out, 0.02)) }).collect()
        }
        _ => {
            // Water: a slap, a sheet that is thrown aside, and drops that fall back, each with the rising tone of its bubble.
            let (slap, spray, drops) = (low_pass(noise, 1900.0 * deep), band(1500.0 * deep, 8000.0 * deep), grains(if runs { 16 } else { 9 }, 0.30, 700.0, 2300.0));
            (0..n).map(|i| { let t = at(i); let falls: f32 = drops.iter().filter(|g| t >= g.0 && g.0 > 0.02).map(|g| { let s = t - g.0; g.2 * (TAU * g.1 * (1.0 + 9.0 * s) * s).sin() * (-s / 0.014).exp() }).sum(); hard * (3.0 * slap[i] * hit(t, 0.0, 0.02) + 1.15 * spray[i] * (t / 0.02).min(1.0) * hit(t, 0.0, 0.07) + 0.42 * falls) }).collect()
        }
    }
}

fn voice(kind: SoundKind, number: usize, floor: Floor, family: u32, rng: &mut Rng) -> Voice {
    let wood = matches!(kind, SoundKind::Run | SoundKind::Walk) && number >= VARIANTS / 2;
    let other = family != 0;
    // The other family is lower and longer, with other mixtures: another recording of the same thing.
    let (deep, long) = if other { (rng.range_f32(0.62, 0.8), rng.range_f32(1.3, 1.6)) } else { (rng.range_f32(0.88, 1.15), rng.range_f32(0.85, 1.15)) };
    // Rifles differ more from each other than one shot of a rifle from the next.
    let deep = if kind == SoundKind::Shot { deep * (0.8 + 0.4 * number as f32 / (VARIANTS - 1) as f32) } else { deep };
    let secs = match kind {
        SoundKind::Shot => 0.9,
        SoundKind::Run | SoundKind::Walk => match floor { Floor::Steel => 0.34, Floor::Puddle => 0.36, Floor::Gravel | Floor::Leaves => 0.26, Floor::Mud => 0.28, Floor::Grass | Floor::Sand => 0.2, _ => 0.16 },
        SoundKind::Search => 0.7,
        SoundKind::Reload => 0.7,
        SoundKind::Pin => 0.3,
        SoundKind::Blast => 1.6,
        SoundKind::Glass => 0.6,
        SoundKind::Door => 0.55,
        SoundKind::Kick => 0.6,
        SoundKind::Crack => 0.28,
        SoundKind::Rotor => 0.34,
        SoundKind::Wire => 0.75,
        SoundKind::Press => 0.12,
        SoundKind::Call => 0.55,
        SoundKind::Answer => 0.42,
    } * if kind == SoundKind::Rotor { 1.0 } else { long };
    let n = (secs * AUDIO_RATE as f32) as usize;
    let noise: Vec<f32> = (0..n).map(|_| rng.range_f32(-1.0, 1.0)).collect();
    let clear: Vec<f32> = match kind {
        SoundKind::Shot => {
            let (body, tail) = (low_pass(&noise, 2600.0 * deep), low_pass(&noise, 700.0 * deep));
            let (crack, boom) = if other { (0.45, 0.9) } else { (0.8, 0.6) };
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32 / long;
                    let hz = (95.0 - 60.0 * t.min(0.5)) * deep;
                    crack * noise[i] * (-t / 0.005).exp() + 1.6 * body[i] * (-t / 0.045).exp() + boom * (std::f32::consts::TAU * hz * t).sin() * (-t / 0.09).exp() + 1.8 * tail[i] * (-t / 0.25).exp()
                })
                .collect()
        }
        SoundKind::Run | SoundKind::Walk if floor == Floor::Steel => {
            // A boot on a grating: a click, and the plate that rings on in tones that do not fit together.
            let (thud, hz) = (low_pass(&noise, 500.0 * deep), rng.range_f32(480.0, 640.0) * deep);
            let hard = if kind == SoundKind::Run { 1.0 } else { 0.7 };
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let ring: f32 = [(1.0, 0.5, 0.09), (2.76, 0.32, 0.06), (5.4, 0.2, 0.035)].iter().map(|(of, much, long)| much * (std::f32::consts::TAU * hz * of * t).sin() * (-t / long).exp()).sum();
                    hard * ((t / 0.002).min(1.0) * ring + 3.6 * thud[i] * (-t / 0.025).exp() + 0.35 * noise[i] * (-t / 0.004).exp())
                })
                .collect()
        }
        SoundKind::Run | SoundKind::Walk if TREADS.contains(&floor) => tread(floor, kind == SoundKind::Run, &noise, n, deep, long, rng),
        SoundKind::Run | SoundKind::Walk if floor == Floor::Concrete => {
            // Short and hard, heel and toe, with a little grit.
            let (thud, slap) = (low_pass(&noise, 420.0 * deep), low_pass(&noise, 4200.0 * deep));
            let (hard, toe) = (if kind == SoundKind::Run { 1.0 } else { 0.7 }, rng.range_f32(0.05, 0.075) * long);
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let hit = |at: f32, wide: f32| if t < at { 0.0 } else { (-(t - at) / wide).exp() };
                    hard * (5.0 * thud[i] * (hit(0.0, 0.02) + 0.6 * hit(toe, 0.016)) + 1.1 * slap[i] * (hit(0.0, 0.007) + 0.7 * hit(toe, 0.006)) + 0.12 * slap[i] * hit(toe, 0.04))
                })
                .collect()
        }
        SoundKind::Search => {
            // Things pushed aside: dull rubs and a few small knocks of metal, never twice at the same moment.
            let rub = low_pass(&noise, 1800.0 * deep);
            let knocks: Vec<(f32, f32)> = (0..6).map(|_| (rng.range_f32(0.02, 0.6) * long, rng.range_f32(900.0, 2600.0) * deep)).collect();
            let (a, b) = (rng.range_f32(5.0, 8.0), rng.range_f32(0.0, 3.0));
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let knock: f32 = knocks.iter().filter(|k| t >= k.0).map(|k| (std::f32::consts::TAU * k.1 * (t - k.0)).sin() * (-(t - k.0) / 0.012).exp()).sum();
                    1.3 * rub[i] * (std::f32::consts::TAU * a * t + b).sin().max(0.0) + 0.6 * knock
                })
                .collect()
        }
        SoundKind::Run | SoundKind::Walk => {
            let hard = if kind == SoundKind::Run { 1.0 } else { 0.7 };
            let (thud, grass) = (low_pass(&noise, 320.0 * deep * hard), low_pass(&noise, 2400.0 * deep));
            let toe = rng.range_f32(0.045, 0.07) * long;
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let hit = |at: f32, wide: f32| if t < at { 0.0 } else { ((t - at) / 0.003).min(1.0) * (-(t - at) / (wide * long)).exp() };
                    let plank = if wood { 0.55 * (std::f32::consts::TAU * 190.0 * deep * t).sin() * hit(0.0, 0.035) } else { 0.0 };
                    plank + 6.0 * thud[i] * (hit(0.0, 0.028) + 0.6 * hit(toe, 0.022)) + if wood { 0.3 } else { 1.0 } * if other { 0.35 } else { 0.7 } * grass[i] * hit(0.0, 0.05)
                })
                .collect()
        }
        SoundKind::Rotor => {
            // Four motors a little apart, each a row of tones over the beat of its blades, and the air they throw. It comes and goes softly, so that one
            // follows the other without a seam.
            let hz: [f32; 4] = std::array::from_fn(|_| rng.range_f32(182.0, 214.0));
            let air = low_pass(&noise, 3200.0);
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let tones: f32 = hz.iter().map(|hz| [(1.0, 1.0), (2.0, 0.7), (3.0, 0.45), (4.0, 0.4), (6.0, 0.25), (9.0, 0.12)].iter().map(|(of, much)| much * (std::f32::consts::TAU * hz * of * t).sin()).sum::<f32>()).sum();
                    let swells = (std::f32::consts::PI * i as f32 / n as f32).sin().powi(2);
                    swells * (0.22 * tones + 1.1 * air[i])
                })
                .collect()
        }
        SoundKind::Wire => {
            // Many thin rings that do not agree, each struck a little later than the last, and cloth that tears.
            let rings: Vec<(f32, f32)> = (0..9).map(|k| (rng.range_f32(1100.0, 5200.0) * deep, 0.03 * k as f32 * rng.range_f32(0.6, 1.5))).collect();
            let cloth = low_pass(&noise, 3800.0);
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let sings: f32 = rings.iter().filter(|(_, at)| t > *at).map(|(hz, at)| (std::f32::consts::TAU * hz * (t - at)).sin() * (-(t - at) / 0.11).exp()).sum();
                    0.22 * sings + 0.5 * cloth[i] * (-t / 0.09).exp()
                })
                .collect()
        }
        SoundKind::Call | SoundKind::Answer => {
            // A voice: pulses of the throat through the two hollows of the mouth, which move from one vowel to the next. A question goes up, an answer comes down.
            let asks = kind == SoundKind::Call;
            let hz = rng.range_f32(105.0, 150.0) * deep;
            let (a, b) = if asks { ([480.0, 1900.0], [420.0, 900.0]) } else { ([700.0, 1250.0], [380.0, 2100.0]) };
            let breath = low_pass(&noise, 3000.0);
            let (mut turn, mut state) = (0.0f32, [[0.0f32; 2]; 2]);
            (0..n)
                .map(|i| {
                    let part = i as f32 / n as f32;
                    let pitch = hz * if asks { 1.0 + 0.45 * part } else { 1.25 - 0.35 * part };
                    turn += pitch / AUDIO_RATE as f32;
                    if turn > 1.0 { turn -= 1.0; }
                    let throat = (1.0 - turn * 2.6).max(-0.25) + 0.12 * breath[i];
                    let mut out = 0.0;
                    for (k, s) in state.iter_mut().enumerate() {
                        let f = (a[k] + (b[k] - a[k]) * part) * deep.sqrt();
                        let (w, r) = (std::f32::consts::TAU * f / AUDIO_RATE as f32, 0.985f32);
                        let v = throat * (1.0 - r) * 2.0 + 2.0 * r * w.cos() * s[0] - r * r * s[1];
                        (s[1], s[0]) = (s[0], v);
                        out += v * if k == 0 { 1.0 } else { 0.6 };
                    }
                    // Two syllables.
                    out * (std::f32::consts::PI * (part * 2.0).fract()).sin().powf(0.6) * (1.0 - part * 0.3)
                })
                .collect()
        }
        SoundKind::Press => {
            // Brass that slides under the lips of a magazine, and its spring.
            let hz = rng.range_f32(2600.0, 3600.0) * deep;
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    (std::f32::consts::TAU * hz * t).sin() * (-t / 0.012).exp() * 0.6 + noise[i] * (-((t - 0.05) / 0.012).powi(2)).exp() * 0.5
                })
                .collect()
        }
        SoundKind::Pin => {
            // A thin ring of metal and the spring lever after it.
            let (hz, lever) = (rng.range_f32(4200.0, 5600.0) * deep, rng.range_f32(0.07, 0.11));
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let ring = ((std::f32::consts::TAU * hz * t).sin() + 0.5 * (std::f32::consts::TAU * hz * 1.51 * t).sin()) * (-t / 0.05).exp();
                    let click = if t < lever { 0.0 } else { noise[i] * (-(t - lever) / 0.006).exp() };
                    0.5 * ring + 0.8 * click
                })
                .collect()
        }
        SoundKind::Glass => {
            // A crack, and shards that ring as they fall.
            let shards: Vec<(f32, f32, f32)> = (0..14).map(|_| (rng.range_f32(0.0, 0.32) * long, rng.range_f32(3200.0, 8800.0) * deep, rng.range_f32(0.1, 0.4))).collect();
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let ring: f32 = shards.iter().filter(|s| t >= s.0).map(|&(at, hz, much)| much * (std::f32::consts::TAU * hz * (t - at)).sin() * (-(t - at) / 0.03).exp()).sum();
                    0.9 * noise[i] * (-t / 0.012).exp() + ring
                })
                .collect()
        }
        SoundKind::Door => {
            // The latch, hinges that groan as it swings, and the dull knock of wood at the end.
            let (thud, wood) = (low_pass(&noise, 260.0 * deep), low_pass(&noise, 900.0 * deep));
            let (hz, end) = (rng.range_f32(210.0, 340.0) * deep, 0.36 * long);
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let groans = (std::f32::consts::TAU * (hz * t + 14.0 * t * t)).sin() * (0.5 + 0.5 * (std::f32::consts::TAU * 23.0 * t).sin()) * (t / 0.08).min(1.0) * ((end - t) / 0.08).clamp(0.0, 1.0);
                    let knock = if t < end { 0.0 } else { (-(t - end) / 0.035).exp() };
                    0.9 * wood[i] * (-t / 0.012).exp() + 0.12 * groans + 5.0 * thud[i] * knock + 0.8 * (std::f32::consts::TAU * 118.0 * deep * t).sin() * knock
                })
                .collect()
        }
        SoundKind::Kick => {
            // The boot on hollow wood, the frame that splinters, and the leaf that comes to a stop.
            let (boom, wood) = (low_pass(&noise, 170.0 * deep), low_pass(&noise, 1500.0 * deep));
            let splinters: Vec<(f32, f32)> = (0..7).map(|_| (rng.range_f32(0.004, 0.11) * long, rng.range_f32(0.3, 0.9))).collect();
            let (hz, stop) = (rng.range_f32(82.0, 104.0) * deep, rng.range_f32(0.15, 0.19) * long);
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let after = |at: f32, wide: f32| if t < at { 0.0 } else { (-(t - at) / wide).exp() };
                    let snaps: f32 = splinters.iter().map(|&(at, much)| much * after(at, 0.007)).sum();
                    let hollow = (std::f32::consts::TAU * hz * t).sin() * after(0.0, 0.075) + 0.6 * (std::f32::consts::TAU * hz * 2.3 * t).sin() * after(0.0, 0.04);
                    (t / 0.004).min(1.0) * (0.75 * hollow + 5.0 * boom[i] * (after(0.0, 0.06) + 0.6 * after(stop, 0.05)) + 0.9 * wood[i] * snaps + 1.0 * wood[i] * after(stop, 0.03))
                })
                .collect()
        }
        SoundKind::Crack => {
            // A hard shell that splits, and a few pieces that rattle down.
            let (hz, wood) = (rng.range_f32(900.0, 1300.0) * deep, low_pass(&noise, 3000.0 * deep));
            let falls: Vec<f32> = (0..4).map(|_| rng.range_f32(0.07, 0.22) * long).collect();
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let ring = 0.5 * ((std::f32::consts::TAU * hz * t).sin() + 0.6 * (std::f32::consts::TAU * hz * 2.76 * t).sin()) * (-t / 0.02).exp();
                    let rattles: f32 = falls.iter().filter(|at| t >= **at).map(|at| (-(t - at) / 0.008).exp()).sum();
                    ring + 1.1 * wood[i] * (-t / 0.014).exp() + 0.45 * wood[i] * rattles
                })
                .collect()
        }
        SoundKind::Blast => {
            let (body, tail) = (low_pass(&noise, 900.0 * deep), low_pass(&noise, 240.0 * deep));
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32 / long;
                    2.4 * body[i] * (-t / 0.09).exp() + (std::f32::consts::TAU * (55.0 - 20.0 * t.min(1.0)) * deep * t).sin() * (-t / 0.2).exp() + 4.0 * tail[i] * (-t / 0.45).exp()
                })
                .collect()
        }
        SoundKind::Reload => {
            let clicks: Vec<(f32, f32)> = [0.02, 0.27, 0.52].iter().map(|at| (at * long + rng.range_f32(0.0, 0.04), rng.range_f32(1500.0, 3800.0) * deep)).collect();
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let ring = |&(at, hz): &(f32, f32)| if t < at { 0.0 } else { ((std::f32::consts::TAU * hz * (t - at)).sin() + 0.8 * noise[i]) * (-(t - at) / 0.012).exp() };
                    clicks.iter().map(ring).sum::<f32>() * 0.6
                })
                .collect()
        }
    };
    // The end fades, so that no voice stops with a click.
    let fade = (n / 10).max(1);
    let clear: Vec<f32> = clear.iter().enumerate().map(|(i, v)| v * ((n - i) as f32 / fade as f32).min(1.0)).collect();
    let room = [answers(&clear, rng), answers(&clear, rng)];
    Voice { room, dull: low_pass(&clear, 420.0).iter().map(|v| v * 1.3).collect(), clear }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot_from(at: [f32; 3], wall: bool) -> (Vec<f32>, Vec<f32>, Vec<Heard>) {
        let mut m = Mixer::new(1, 0);
        m.make(SoundKind::Shot, 1, at, 1);
        let mut out = Vec::new();
        for step in 1..=30 {
            m.step(step, [0.0, 1.6, 0.0], 0.0, &|_| wall, &mut out);
        }
        assert_eq!(out.len(), 2 * AUDIO_RATE as usize);
        let ear = |e: usize| out.iter().skip(e).step_by(2).map(|v| f32::from(*v) / 32_768.0).collect::<Vec<_>>();
        (ear(0), ear(1), m.heard)
    }

    fn power(v: &[f32]) -> f32 {
        v.iter().map(|x| x * x).sum()
    }

    fn starts(v: &[f32]) -> usize {
        v.iter().position(|x| x.abs() > 0.05).expect("something sounds")
    }

    #[test]
    fn a_sound_on_the_right_is_louder_and_sooner_in_the_right_ear() {
        let (left, right, heard) = shot_from([20.0, 1.6, 0.0], false);
        assert!(power(&right) > 2.0 * power(&left));
        assert!(starts(&right) < starts(&left));
        assert!((heard[0].bearing - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
        let (left, right, _) = shot_from([0.0, 1.6, 20.0], false);
        assert!((power(&right) / power(&left) - 1.0).abs() < 0.05);
    }

    #[test]
    fn a_far_sound_comes_later_and_softer_and_a_wall_dulls_it() {
        let (near, ..) = shot_from([0.0, 1.6, 10.0], false);
        let (far, _, heard) = shot_from([0.0, 1.6, 100.0], false);
        let late = starts(&far) as f32 - starts(&near) as f32;
        assert!((late / AUDIO_RATE as f32 - 90.0 / SPEED_OF_SOUND).abs() < 0.02, "{late}");
        assert!(power(&near) > 5.0 * power(&far));
        assert_eq!(heard.len(), 1);
        let (walled, ..) = shot_from([0.0, 1.6, 10.0], true);
        let edges = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / power(v);
        assert!(edges(&walled) < 0.5 * edges(&near));
    }

    /// Of a voice: where the middle of its loudness lies among the tones (in Hz, by how often it changes its sign), and how long it takes to die down.
    fn of(v: &[f32]) -> (f32, f32) {
        let all: f32 = v.iter().map(|v| v * v).sum::<f32>().max(1e-9);
        let (mut crosses, mut gone, mut late) = (0.0f32, 0.0f32, 0.0f32);
        for (i, w) in v.windows(2).enumerate() {
            crosses += if w[0] * w[1] < 0.0 { w[0].abs() + w[1].abs() } else { 0.0 };
            gone += w[0].abs();
            late += w[0] * w[0] * i as f32;
        }
        (crosses / gone.max(1e-9) * AUDIO_RATE as f32 / 4.0, late / all / AUDIO_RATE as f32)
    }

    #[test]
    fn every_floor_has_a_voice_of_its_own() {
        let m = Mixer::new(1, 0);
        let mut m2 = m.clone();
        let kinds = [Floor::Soil, Floor::Wood, Floor::Steel, Floor::Concrete].into_iter().chain(TREADS).collect::<Vec<_>>();
        let mut voices = Vec::new();
        for (n, f) in kinds.iter().enumerate() {
            m2.make_with(SoundKind::Run, 3, [0.0; 3], 1, 0, *f);
            let k = m2.made[n].voice;
            assert!(!voices.contains(&k), "{f:?} sounds as another does");
            voices.push(k);
        }
        let about = |f: Floor| of(&m.voices[voices[kinds.iter().position(|k| *k == f).unwrap()]].clear);
        // Dull and short, or bright, or long: as one knows them.
        assert!(about(Floor::Leaves).0 > 1.5 * about(Floor::Sand).0 && about(Floor::Tile).0 > about(Floor::Soil).0, "{:?} {:?} {:?}", about(Floor::Leaves), about(Floor::Sand), about(Floor::Tile));
        assert!(about(Floor::Puddle).1 > 1.5 * about(Floor::Asphalt).1 && about(Floor::Steel).1 > about(Floor::Concrete).1, "{:?} {:?}", about(Floor::Puddle), about(Floor::Asphalt));
        // None is much louder than the others: how far each carries is said apart.
        let loud: Vec<f32> = voices.iter().map(|k| m.voices[*k].clear.iter().fold(0.0f32, |a, v| a.max(v.abs()))).collect();
        assert!(loud.iter().all(|l| (0.4..=1.6).contains(l)), "{loud:?}");
        // For the ear: SHOW=FOLDER writes eight steps on each floor, one after the other.
        if let Some(folder) = std::env::var_os("SHOW") {
            for (f, k) in kinds.iter().zip(&voices) {
                let mut out = vec![0.0f32; AUDIO_RATE as usize * 3];
                for s in 0..8 {
                    let v = &m.voices[*k + s % 2];
                    let at = s * AUDIO_RATE as usize * 33 / 100;
                    v.clear.iter().enumerate().for_each(|(i, v)| out[at + i] += v * 0.6);
                }
                let pcm: Vec<u8> = out.iter().flat_map(|v| ((v.tanh() * 30_000.0) as i16).to_le_bytes()).collect();
                let mut wav = Vec::new();
                wav.extend_from_slice(b"RIFF");
                wav.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
                wav.extend_from_slice(b"WAVEfmt ");
                wav.extend_from_slice(&16u32.to_le_bytes());
                for v in [1u16, 1] { wav.extend_from_slice(&v.to_le_bytes()); }
                wav.extend_from_slice(&AUDIO_RATE.to_le_bytes());
                wav.extend_from_slice(&(AUDIO_RATE * 2).to_le_bytes());
                for v in [2u16, 16] { wav.extend_from_slice(&v.to_le_bytes()); }
                wav.extend_from_slice(b"data");
                wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
                wav.extend_from_slice(&pcm);
                std::fs::write(std::path::Path::new(&folder).join(format!("step_{f:?}.wav").to_lowercase()), wav).unwrap();
            }
        }
    }

    #[test]
    fn what_is_heard_under_somebody_is_what_is_painted_there() {
        use super::super::{Battle, BattleConfig};
        let b = Battle::new(5, BattleConfig { size_m: 800.0, bots: 1, like: false, drones: false, ..BattleConfig::field() });
        let mut all = std::collections::BTreeMap::new();
        for k in 0..4000u32 {
            let (x, z) = (20.0 + (k % 63) as f32 * 12.1, 20.0 + (k / 63) as f32 * 11.9);
            if b.room_of([x, b.land.height(x, z) + 0.3, z]).is_none() {
                *all.entry(format!("{:?}", b.floor_for(SoundKind::Run, [x, b.land.height(x, z), z]))).or_insert(0) += 1;
            }
        }
        assert!(["Grass", "Puddle", "Soil", "Leaves"].iter().all(|f| all.get(*f).is_some_and(|n| *n > 5)) && all.len() >= 6, "{all:?}");
        // Under a roof it is what the room has on its floor.
        let h = b.houses.iter().take(60).filter_map(|h| { let m = [(h.lo[0] + h.hi[0]) / 2.0, h.floor + 0.02, (h.lo[1] + h.hi[1]) / 2.0]; b.room_of([m[0], m[1] + 0.3, m[2]]).map(|_| b.floor_for(SoundKind::Walk, m)) }).collect::<Vec<_>>();
        assert!([Floor::Wood, Floor::Tile, Floor::Concrete].iter().all(|f| h.contains(f)) && !h.contains(&Floor::Grass), "{h:?}");
        // By the published rules steps are as they always were.
        let old = Battle::new(5, BattleConfig { size_m: 800.0, bots: 1, ..BattleConfig::official_close() });
        assert_eq!(old.floor_for(SoundKind::Run, [100.0, old.land.height(100.0, 100.0), 100.0]), Floor::Soil);
    }
}
