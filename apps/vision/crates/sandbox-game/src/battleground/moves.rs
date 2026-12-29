//! Over a sill, through the air and down on the ground again, with `close`: how high somebody is just then, how deep he ducks and what he cannot do
//! meanwhile. How it looks is in figure/people.rs. The paces are assumed: nobody publishes them.

use super::sound::SoundKind;
use super::world::{turn_between, Battle, Fighter, TALL};

/// Where a vault goes and how much of it is left.
#[derive(Clone, Copy, Debug)]
pub(super) struct Vault {
    pub to: (f32, f32),
    pub left: u32,
    /// All its steps; 0 by the other rules: there he slides over at an even pace.
    pub of: u32,
    /// Where it began, the way it goes, and how far it is on that way to what he goes over.
    pub from: [f32; 3],
    pub way: f32,
    pub near: f32,
    /// How high that is, over where he stood.
    pub top: f32,
}

/// The parts of a vault: until here he comes up to the sill, and from there on he lets himself down behind it.
const UP: f32 = 0.32;
const DOWN: f32 = 0.7;
/// How much of his height somebody ducks away over a sill.
const DUCKS: f32 = 0.6;

pub(super) fn soft(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Vault {
    pub fn part(&self) -> f32 {
        1.0 - self.left as f32 / self.of as f32
    }

    /// 1 while he is over it.
    pub fn over(&self) -> f32 {
        soft(0.0, UP, self.part()) * (1.0 - soft(DOWN, 1.0, self.part()))
    }

    /// Where he is: the place over the ground, and how much higher than he stood. He comes close first, then goes over, then lets himself down.
    pub fn at(&self) -> ([f32; 2], f32) {
        let whole = (self.to.0 - self.from[0]).hypot(self.to.1 - self.from[2]);
        let (first, second) = ((self.near - 0.28).max(0.0), whole - 0.3);
        let p = self.part();
        let far = if p < UP { first * p / UP } else if p < DOWN { first + (second - first) * (p - UP) / (DOWN - UP) } else { second + (whole - second) * (p - DOWN) / (1.0 - DOWN) };
        // His feet, drawn up, pass a hand over it.
        ([self.from[0] + self.way.sin() * far, self.from[2] + self.way.cos() * far], (self.top - 0.22).max(0.0) * self.over())
    }

    /// Where his hand is on it, as he sees it: to the right, up from his feet, and before him.
    pub fn hold(&self, f: &Fighter) -> [f32; 3] {
        let far = (f.x - self.from[0]) * self.way.sin() + (f.z - self.from[2]) * self.way.cos();
        [-0.24, self.from[1] + self.top - f.y + 0.03, self.near + 0.1 - far]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lands {
    /// Deep into the knees, a hand to the ground, and up again.
    Knees,
    /// Over his shoulder, on the way he went.
    Rolls,
    /// Down on hands and feet, and slowly up.
    Hard,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Landing {
    pub how: Lands,
    pub left: u32,
    pub way: f32,
    /// 0 to 1: how far he had spread his arms by then.
    pub spread: f32,
    /// He hung under a canopy till then.
    pub hung: bool,
}

/// Metres a second at which one goes into the knees: from 1.8 m. From 3.8 m on who goes forward rolls, and from 8 m nobody does any more.
pub(super) const KNEES: f32 = 6.0;
const ROLLS: f32 = 8.6;
const HARD: f32 = 12.5;
/// How much lower he is at the deepest.
const DEEP: f32 = 0.78;

impl Lands {
    pub fn steps(self) -> u32 {
        match self { Lands::Knees => 16, Lands::Rolls => 27, Lands::Hard => 42 }
    }
}

impl Landing {
    pub fn part(&self) -> f32 {
        1.0 - self.left as f32 / self.how.steps() as f32
    }

    /// How deep he is down, 0 to 1.
    pub fn deep(&self) -> f32 {
        let (down, up) = match self.how { Lands::Knees => (0.28, 0.45), Lands::Rolls => (0.18, 0.78), Lands::Hard => (0.12, 0.55) };
        soft(0.0, down, self.part()) * (1.0 - soft(up, 1.0, self.part()))
    }
}

impl Fighter {
    /// How much lower his head is than his stance says: over a sill and while he lands.
    pub fn dips(&self) -> f32 {
        let by = self.lands.map_or(0.0, |l| DEEP * l.deep()).max(self.vault.filter(|v| v.of > 0).map_or(0.0, |v| DUCKS * v.over()));
        by * ((TALL[self.stance] - 1.0) / (TALL[0] - 1.0)).max(0.0)
    }

    /// How far he has spread arms and legs in the air, 0 to 1.
    pub(super) fn spreads(&self) -> f32 {
        soft(0.0, 9.0, self.flies as f32)
    }

    /// How fast his feet carry him just now, of what they can.
    pub(super) fn pace(&self) -> f32 {
        match self.lands { None => 1.0, Some(Landing { how: Lands::Knees, .. }) => 0.3, _ => 0.0 }
    }

    /// Both hands are needed, or he is in the air.
    pub(super) fn has_no_hand(&self) -> bool {
        self.lands.is_some() || self.vault.is_some() || self.flies > 3
    }
}

impl Battle {
    /// Somebody comes to the ground at so many metres a second. With `close` one sees and hears it.
    pub(super) fn comes_down(&mut self, i: usize, fast: f32) {
        let spread = self.fighters[i].spreads();
        self.fighters[i].flies = 0;
        if !self.config.close || fast < KNEES {
            return;
        }
        let hangs = self.air.is_some();
        let f = &mut self.fighters[i];
        let goes = f.moving && f.stance == 0;
        let hung = i == 0 && hangs;
        let how = if fast >= HARD || fast >= ROLLS && !goes { Lands::Hard } else if fast >= ROLLS { Lands::Rolls } else { Lands::Knees };
        f.lands = Some(Landing { how, left: how.steps(), way: f.yaw, spread, hung });
        let at = [f.x, f.y + 0.05, f.z];
        self.sound(SoundKind::Run, i, at);
        if i == 0 && self.air.is_none() {
            self.tally.drops += 1;
        }
    }

    /// One step of a landing. Who rolls comes on by two metres.
    pub(super) fn lands_on(&mut self, i: usize) {
        let Some(landing) = self.fighters[i].lands else { return };
        if landing.how == Lands::Rolls && (0.15..0.8).contains(&landing.part()) {
            self.fighters[i].lands = None;
            let gone = self.fighters[i].stride;
            self.walk(i, landing.way, 3.6);
            self.fighters[i].stride = gone;
        }
        self.fighters[i].lands = (landing.left > 1).then_some(Landing { left: landing.left - 1, ..landing });
    }

    /// Whether he looks somewhere else than he goes over a sill or rolls: his body does not turn with his head.
    pub(super) fn body_turns(&self, i: usize) -> f32 {
        let f = &self.fighters[i];
        let way = f.vault.filter(|v| v.of > 0).map(|v| v.way).or(f.lands.filter(|l| l.how == Lands::Rolls).map(|l| l.way));
        way.map_or(0.0, |way| turn_between(f.yaw, way))
    }
}

#[cfg(test)]
mod tests {
    use super::super::rooms::{Opening, STOREY};
    use super::super::{Battle, BattleConfig, StepInput};
    use super::*;

    fn island(close: bool) -> Battle {
        let config = if close { BattleConfig::official_close() } else { BattleConfig { official_screen: true, ..BattleConfig::official_like() } };
        let mut b = Battle::new(3, BattleConfig { bots: 1, size_m: 800.0, ..config });
        b.set_down(400.0, 400.0, 0.0);
        b
    }

    /// The player before a window of this storey, inside, with a rifle.
    fn before_a_window(b: &mut Battle, storey: u32) -> Opening {
        let out = |o: &Opening, far: f32| [o.at[0] + o.out.sin() * far, o.at[1] - 1.6, o.at[2] + o.out.cos() * far];
        let level = |b: &Battle, o: &Opening| { let p = out(o, 0.8); (b.support(p[0], p[2], p[1]) - (p[1] - storey as f32 * STOREY)).abs() < 0.15 };
        let o = *b.houses.iter().flat_map(|h| &h.openings).find(|o| o.window && o.storey == storey && o.pane.is_some() && b.room_for(out(o, -0.7)) && b.support(out(o, -0.7)[0], out(o, -0.7)[2], o.at[1] - 1.6) > o.at[1] - 1.7 && b.room_for(out(o, 0.8)) && level(b, o)).expect("a window");
        let at = out(&o, -0.7);
        let me = &mut b.fighters[0];
        (me.x, me.y, me.z, me.yaw, me.pitch, me.armed, me.mag) = (at[0], at[1], at[2], o.out, 0.0, true, 30);
        o
    }

    #[test]
    fn who_vaults_goes_over_the_sill_under_the_lintel_and_through_the_glass() {
        let mut b = island(true);
        let o = before_a_window(&mut b, 0);
        let floor = b.player().y;
        b.act_unseen(&[StepInput::hold(&["Space"], 1)]).unwrap();
        assert!(b.player().vault.is_some() && b.broken.is_empty(), "the glass breaks when he gets there");
        let mut highest = 0.0f32;
        for step in 0..30 {
            let me = b.player();
            let past = (me.x - o.at[0]) * o.out.sin() + (me.z - o.at[2]) * o.out.cos();
            if past.abs() < 0.1 {
                assert!(me.y - floor > 0.7 && me.y + TALL[0] - me.dips() - floor < 2.2, "step {step}: feet at {}, head at {}", me.y - floor, me.y + TALL[0] - me.dips() - floor);
                assert!(!b.broken.is_empty());
            }
            highest = highest.max(me.y - floor);
            // Nothing else can be done meanwhile.
            if me.vault.is_some() {
                b.act_unseen(&[StepInput { keys: vec!["r".into()], buttons: vec!["0".into()], ..Default::default() }]).unwrap();
                assert!(b.player().mag == 30 && b.player().reload_left == 0);
            } else {
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
            }
        }
        let me = b.player();
        assert!(highest > 0.7 && me.vault.is_none() && (me.x - o.at[0]) * o.out.sin() + (me.z - o.at[2]) * o.out.cos() > 0.3);
        assert_eq!((b.truth().vaults, b.truth().drops, b.truth().panes_broken), (1, 0, 1));
        // By the other rules he slides over at the height he stood at.
        let mut b = island(false);
        before_a_window(&mut b, 0);
        let floor = b.player().y;
        b.act_unseen(&[StepInput::hold(&["Space"], 1)]).unwrap();
        for _ in 0..20 {
            assert!(b.player().y == floor && b.player().dips() == 0.0);
            b.act_unseen(&[StepInput::wait(1)]).unwrap();
        }
    }

    #[test]
    fn who_comes_down_from_a_storey_goes_into_his_knees_and_neither_runs_nor_shoots() {
        let mut b = island(true);
        before_a_window(&mut b, 1);
        b.act_unseen(&[StepInput::hold(&["Space"], 1)]).unwrap();
        let mut left = 200;
        while b.player().lands.is_none() {
            b.act_unseen(&[StepInput::wait(1)]).unwrap();
            left -= 1;
            assert!(left > 0, "he never comes down");
        }
        assert!(b.noises.iter().any(|n| n.kind == SoundKind::Run && n.by == 0), "it is heard");
        let (at, mag) = ((b.player().x, b.player().z), b.player().mag);
        let (mut lowest, mut lasts, before) = (9.0f32, 0, b.player().y);
        while b.player().lands.is_some() {
            b.act_unseen(&[StepInput { buttons: vec!["0".into()], ..StepInput::hold(&["w", "LeftShift"], 1) }]).unwrap();
            (lowest, lasts) = (lowest.min(b.camera()[1].min(b.player().eye()[1]) - before), lasts + 1);
        }
        assert!((12..=20).contains(&lasts), "{lasts} steps");
        assert!(lowest < 1.1, "the eye stays at {lowest}");
        assert_eq!(b.player().mag, mag);
        assert!((b.player().x - at.0).hypot(b.player().z - at.1) < 1.2);
        assert!(b.player().health == 100.0 && b.truth().drops == 1);
        b.act_unseen(&[StepInput { buttons: vec!["0".into()], ..Default::default() }]).unwrap();
        assert!(b.player().mag < mag, "then he can shoot again");
    }

    #[test]
    fn the_higher_he_falls_the_longer_he_lands_and_the_more_it_hurts() {
        let falls = |high: f32, keys: &[&str]| {
            let mut b = island(true);
            b.clear_field();
            let ground = b.land.height(400.0, 400.0);
            let me = &mut b.fighters[0];
            (me.x, me.y, me.z) = (400.0, ground + high, 400.0);
            let mut how = None;
            for _ in 0..120 {
                b.act_unseen(&[StepInput::hold(keys, 1)]).unwrap();
                how = how.or(b.player().lands.map(|l| l.how));
            }
            (how, b.player().health)
        };
        assert_eq!(falls(1.0, &[]).0, None);
        assert_eq!(falls(STOREY, &[]), (Some(Lands::Knees), 100.0));
        assert_eq!(falls(4.6, &["w"]).0, Some(Lands::Rolls));
        assert_eq!(falls(4.6, &[]).0, Some(Lands::Hard));
        assert_eq!(falls(9.0, &["w"]).0, Some(Lands::Hard));
        let hurt = [STOREY, 5.0, 7.0, 9.0].map(|h| falls(h, &[]).1);
        assert!(hurt.windows(2).all(|w| w[1] < w[0]) && hurt[3] > 0.0, "{hurt:?}");
        assert!(Lands::Knees.steps() < Lands::Rolls.steps() && Lands::Rolls.steps() < Lands::Hard.steps());
    }

    #[test]
    fn nobody_leaps_while_he_vaults_falls_and_lands_and_his_head_is_where_a_round_meets_it() {
        let mut b = island(true);
        before_a_window(&mut b, 1);
        b.act_unseen(&[StepInput::hold(&["Space"], 1)]).unwrap();
        let joints = |b: &Battle| {
            let m = super::super::figure::people::somebody(b.seed, b.player(), 0, b.doing(0), [0.0; 2], 0.0);
            let face = m.all.iter().find(|s| s.paint.kind == super::super::figure::solid::Kind::Face).expect("a face").ends[0].0;
            (m.all.iter().flat_map(|s| s.ends).map(|e| m.world(e.0)).collect::<Vec<_>>(), m.world(face))
        };
        let mut before = joints(&b).0;
        for step in 0..90 {
            b.act_unseen(&[StepInput::wait(1)]).unwrap();
            let (now, face) = joints(&b);
            let most = before.iter().zip(&now).map(|(a, c)| (0..3).map(|k| (a[k] - c[k]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max);
            assert!(now.len() == before.len() && most < 0.55, "step {step}: {most} m at once, {:?}", b.player().lands);
            let me = b.player();
            let head = me.y + TALL[me.stance] - me.dips();
            assert!((head - 0.32..head + 0.02).contains(&face[1]) && (face[0] - me.x).hypot(face[2] - me.z) < 0.16, "step {step}: the face at {face:?}, the head up to {head}");
            before = now;
        }
    }
}
