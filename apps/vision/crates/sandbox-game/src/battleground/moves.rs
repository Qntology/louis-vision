//! Over a sill, through the air and down on the ground again, with `close`: how high somebody is just then, how deep he ducks and what he cannot do
//! meanwhile. How it looks is in figure/people.rs. The paces are assumed: nobody publishes them.

use super::climb::{How, Over};
use super::sound::SoundKind;
use super::world::{turn_between, Battle, Block, Fighter, Solid, TALL};

/// Where a vault goes and how much of it is left.
#[derive(Clone, Copy, Debug)]
pub(super) struct Vault {
    pub to: (f32, f32),
    pub left: u32,
    /// What he goes over and how. None by the other rules: there he slides over at an even pace.
    pub over: Option<Crossing>,
}

/// The same with `close`: where the thing is he goes over.
#[derive(Clone, Copy, Debug)]
pub(super) struct Crossing {
    pub over: Over,
    /// The place on the near edge of the thing before which he goes over it, on the ground he came from, and the way he goes.
    pub at: [f32; 3],
    pub way: f32,
    /// What stands in the opening is broken.
    broke: bool,
    dips: f32,
}

pub(super) fn soft(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Vault {
    pub fn part(&self) -> f32 {
        self.over.map_or(0.0, |c| 1.0 - self.left as f32 / c.over.how.steps() as f32)
    }
}

impl Crossing {
    /// A place in the frame of the thing as one in the world.
    pub fn world(&self, p: [f32; 3]) -> [f32; 3] {
        let (s, c) = self.way.sin_cos();
        [self.at[0] + p[0] * c + p[2] * s, self.at[1] + p[1], self.at[2] - p[0] * s + p[2] * c]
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

/// Metres a second at which one goes into the knees: from 1.8 m. From 4.4 m on who goes forward rolls, and from 8 m nobody does any more.
pub(super) const KNEES: f32 = 6.0;
const ROLLS: f32 = 9.1;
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
        let by = self.lands.map_or(0.0, |l| DEEP * l.deep());
        if let Some(c) = self.vault.and_then(|v| v.over) {
            return c.dips;
        }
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
        self.lands.is_some() || self.vault.is_some() || self.flies > 3 || self.boots.kick.is_some()
    }
}

impl Battle {
    /// What stands between him and `to`, and how he gets over it: found by the block itself, so that a hand comes to lie on it. He turns to a wall
    /// squarely and keeps as far from the frame of a window as his shoulders need. None: there is no room behind it.
    pub(super) fn gets_over(&self, from: [f32; 3], yaw: f32, first: f32) -> Option<(Crossing, (f32, f32))> {
        let (feet, d) = (from[1], [yaw.sin(), yaw.cos()]);
        let p = [from[0] + d[0] * first, from[2] + d[1] * first];
        let low = |b: &Block| b.y[1] > feet + 0.35 && b.y[1] < feet + 1.45 && b.y[0] < feet + 1.0 && !matches!(b.solid, Solid::Glass | Solid::Leaves | Solid::Door) && (0..2).all(|k| p[k] > b.lo[k] - 0.05 && p[k] < b.hi[k] + 0.05);
        let id = self.ids_around(p[0], p[1], 0.1).filter(|i| low(&self.blocks[*i as usize])).max_by(|a, b| self.blocks[*a as usize].y[1].total_cmp(&self.blocks[*b as usize].y[1]))?;
        let b = self.blocks[id as usize];
        let start = [from[0], from[2]];
        // Straight at a wall, which is thin one way; as he looks at anything else.
        let (way, edge, deep) = if b.solid == Solid::Wall {
            let k = usize::from(b.hi[1] - b.lo[1] < b.hi[0] - b.lo[0]);
            let ahead = d[k] > 0.0;
            let face = if ahead { b.lo[k] } else { b.hi[k] };
            let mut edge = [0, 1].map(|a| start[a] + d[a] * (face - start[k]) / d[k].abs().max(0.35).copysign(d[k]));
            edge[k] = face;
            (if k == 0 { std::f32::consts::FRAC_PI_2 } else { 0.0 } + if ahead { 0.0 } else { std::f32::consts::PI }, edge, b.hi[k] - b.lo[k])
        } else {
            let inside = |o: [f32; 2], d: [f32; 2]| { let t = |k: usize| if d[k].abs() < 1e-6 { f32::NEG_INFINITY } else { ((b.lo[k] - o[k]) / d[k]).min((b.hi[k] - o[k]) / d[k]) }; t(0).max(t(1)) };
            let near = inside(start, d).max(0.0);
            let behind = [start[0] + d[0] * 6.0, start[1] + d[1] * 6.0];
            (yaw, [start[0] + d[0] * near, start[1] + d[1] * near], (6.0 - near - inside(behind, d.map(|v| -v))).clamp(0.1, 1.6))
        };
        let (fore, right) = ([way.sin(), way.cos()], [way.cos(), -way.sin()]);
        let mut top = b.y[1] - feet;
        if b.solid == Solid::Rock {
            // A stone is lower than its box where a hand or a foot comes to lie.
            let at = [edge[0] + fore[0] * 0.2, feet + 2.0, edge[1] + fore[1] * 0.2];
            top = (2.0 - self.first_solid(at, [0.0, -1.0, 0.0], 1.7)).clamp(0.3, top);
        }
        let high = [edge[0] + fore[0] * deep / 2.0, feet + top + 0.45, edge[1] + fore[1] * deep / 2.0];
        let free = |by: f32, reach: f32| self.first_solid(high, [right[0] * by, 0.0, right[1] * by], reach);
        let (r, l) = (free(1.0, 0.95), free(-1.0, 0.95));
        let shift = (0.46 - l).max(0.0) - (0.46 - r).max(0.0);
        let at = [edge[0] + right[0] * shift, edge[1] + right[1] * shift];
        let ends = |far: f32| (at[0] + fore[0] * (deep + far), at[1] + fore[1] * (deep + far));
        let good = |to: (f32, f32)| self.is_free_at(to.0, to.1, self.support(to.0, to.1, feet).max(feet - 1.2)).then_some(to);
        let run = top < 0.8 && r > 0.9;
        let (to, end) = run.then(|| good(ends(1.0))).flatten().map(|to| (to, deep + 1.0)).or_else(|| good(ends(0.46)).map(|to| (to, deep + 0.46)))?;
        let beyond = self.support(to.0, to.1, feet) - feet;
        let how = if beyond < -1.2 { How::Leaps } else if !run { How::Climbs } else if top >= 0.5 { How::Swings } else { How::Steps };
        let off = [start[0] - at[0], start[1] - at[1]];
        let start = [off[0] * right[0] + off[1] * right[1], (off[0] * fore[0] + off[1] * fore[1]).min(-0.1)];
        let over = Over { how, top, deep, beyond: if how == How::Leaps { 0.0 } else { beyond }, start, end };
        Some((Crossing { over, at: [at[0], feet, at[1]], way, broke: false, dips: 0.0 }, to))
    }

    /// For pictures: whoever he was, he stands there now and does nothing.
    pub fn lets_go(&mut self, i: usize) {
        let f = &mut self.fighters[i];
        (f.vault, f.lands, f.flies, f.falls) = (None, None, 0, 0.0);
    }

    /// One step over it. False when that was the last one.
    pub(super) fn climbs_on(&mut self, i: usize, vault: Vault, mut c: Crossing) -> bool {
        let on = Vault { left: vault.left - 1, ..vault };
        let part = on.part();
        let (at, dips) = c.over.stands_at(part);
        let at = c.world(at);
        c.dips = dips;
        if !c.broke && part >= c.over.how.breaks_at() {
            c.broke = true;
            let from = c.world([0.0, c.over.top + 0.3, -0.3]);
            self.breaks_panes(from, [c.way.sin(), 0.0, c.way.cos()], c.over.deep + 0.6, i);
        }
        let f = &mut self.fighters[i];
        (f.x, f.y, f.z, f.moving) = (at[0], at[1], at[2], true);
        if on.left > 0 {
            f.vault = Some(Vault { over: Some(c), ..on });
            return true;
        }
        f.vault = None;
        if c.over.how == How::Leaps {
            // He is in the air as the last part of the leap left him.
            f.flies = 9;
        }
        false
    }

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
        let hung = i == self.me && hangs;
        let how = if fast >= HARD || fast >= ROLLS && !goes { Lands::Hard } else if fast >= ROLLS { Lands::Rolls } else { Lands::Knees };
        f.lands = Some(Landing { how, left: how.steps(), way: f.yaw, spread, hung });
        let at = [f.x, f.y + 0.05, f.z];
        self.sound(SoundKind::Run, i, at);
        if i == self.me && self.air.is_none() {
            self.tally.drops += 1;
        }
    }

    /// One step of a landing. Who rolls comes on by two metres.
    pub(super) fn lands_on(&mut self, i: usize) {
        let Some(landing) = self.fighters[i].lands else { return };
        if landing.how == Lands::Rolls && (0.15..0.8).contains(&landing.part()) {
            self.fighters[i].lands = None;
            let gone = self.fighters[i].stride;
            self.sets_his_feet(i, landing.way, 3.6);
            self.fighters[i].stride = gone;
        }
        self.fighters[i].lands = (landing.left > 1).then_some(Landing { left: landing.left - 1, ..landing });
    }

    /// Whether he looks somewhere else than he goes over a sill or rolls: his body does not turn with his head.
    pub(super) fn body_turns(&self, i: usize) -> f32 {
        let f = &self.fighters[i];
        if let Some(turned) = f.turned_to_kick() {
            return turned;
        }
        let way = f.vault.and_then(|v| v.over.map(|c| (c.way, c.over.takes_over(v.part())))).or(f.lands.filter(|l| l.how == Lands::Rolls).map(|l| (l.way, 1.0)));
        way.map_or(0.0, |(way, part)| turn_between(f.yaw, way) * part)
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

    /// A wall so high with a window over it or without, on flat ground or on the edge of an upper floor, and the player before it.
    fn gym(high: f32, lintel: bool, up: f32, aslant: f32, runs: bool) -> Battle {
        let mut b = island(true);
        let (x, z) = (400.0f32, 404.0f32);
        let block = |lo: [f32; 3], hi: [f32; 3], solid: Solid| Block { lo: [x + lo[0], z + lo[2]], hi: [x + hi[0], z + hi[2]], y: [1.0 + up + lo[1], 1.0 + up + hi[1]], solid };
        let mut all = vec![block([-3.0, -5.0, 0.0], [3.0, high, 0.2], Solid::Wall)];
        if lintel {
            all.extend([block([-3.0, 2.2, 0.0], [3.0, 3.0, 0.2], Solid::Wall), block([-3.0, high, 0.0], [-0.9, 2.2, 0.2], Solid::Wall), block([0.9, high, 0.0], [3.0, 2.2, 0.2], Solid::Wall), block([-0.9, high, 0.08], [0.9, 2.2, 0.12], Solid::Glass)]);
        }
        if up > 0.0 {
            all.push(block([-3.0, -0.25, -4.0], [3.0, 0.0, 0.0], Solid::Floor));
        }
        b.sets_up(all);
        let me = &mut b.fighters[0];
        (me.x, me.y, me.z, me.yaw, me.pitch, me.armed, me.mag) = (x - aslant.tan() * 0.7, 1.0 + up, z - 0.7, aslant, 0.0, true, 30);
        if runs {
            (b.fighters[0].x, b.fighters[0].z) = (x, z - 5.0);
            b.act_unseen(&[StepInput::hold(&["w", "LeftShift"], 21)]).unwrap();
        }
        b
    }

    #[test]
    fn who_vaults_goes_over_the_sill_under_the_lintel_and_through_the_glass() {
        let mut b = gym(1.0, true, 0.0, 0.2, false);
        b.act_unseen(&[StepInput::hold(&["Space"], 1)]).unwrap();
        assert!(b.player().vault.is_some() && b.broken.is_empty(), "the glass breaks when he gets there");
        let mut steps = 0;
        while b.player().vault.is_some() {
            let me = b.player();
            if (me.z - 404.1).abs() < 0.15 {
                assert!(me.y + TALL[0] - me.dips() - 1.0 < 2.12 && !b.broken.is_empty(), "his head at {}", me.y + TALL[0] - me.dips() - 1.0);
            }
            // Nothing else can be done meanwhile.
            b.act_unseen(&[StepInput { keys: vec!["r".into()], buttons: vec!["0".into()], ..Default::default() }]).unwrap();
            assert!(b.player().vault.is_none() || b.player().mag == 30 && b.player().reload_left == 0);
            steps += 1;
        }
        assert!((28..=37).contains(&steps) && b.player().z > 404.5 && (b.player().y - 1.0).abs() < 0.01, "{steps} steps, at {}", b.player().z - 404.0);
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

    /// The joints of somebody drawn, by their paint and place: too much is made of him to name every one, so only how far any of them goes in a step.
    #[test]
    fn what_carries_him_keeps_its_place_and_nothing_of_him_goes_through_the_wall() {
        let mut bad: Vec<String> = Vec::new();
        for (high, lintel, up, aslant, runs, how) in [(1.0, true, 0.0, 0.0, false, How::Climbs), (1.0, true, 0.0, 0.5, false, How::Climbs), (1.3, false, 0.0, 0.0, false, How::Climbs), (0.9, false, 0.0, -0.4, false, How::Climbs), (0.65, false, 0.0, 0.0, true, How::Swings), (0.75, false, 0.0, 0.0, true, How::Swings), (0.42, false, 0.0, 0.0, true, How::Steps), (1.0, true, STOREY, 0.0, false, How::Leaps)] {
            let mut b = gym(high, lintel, up, aslant, runs);
            b.act_unseen(&[StepInput::hold(&["w", "Space"], 1)]).unwrap();
            let name = format!("{how:?} over {high}, aslant {aslant}");
            assert_eq!(b.player().vault.and_then(|v| v.over).map(|c| c.over.how), Some(how), "{name}");
            let mut before: Option<[[f32; 3]; 8]> = None;
            let mut alike = 0;
            // Where each hand and foot rests, since when, and how often one did.
            let mut rests = 0;
            while let Some((v, c)) = b.player().vault.and_then(|v| v.over.map(|c| (v, c))) {
                let body = c.over.body(v.part());
                let floor = 1.0 + up;
                let now = [body.hips, body.neck, body.head, body.hand[0], body.hand[1], body.foot[0], body.foot[1], body.hips].map(|p| c.world(p));
                let apart = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
                if let Some(was) = before {
                    let most = was.iter().zip(&now).map(|(a, b)| apart(*a, *b)).fold(0.0, f32::max);
                    if most >= if how == How::Climbs || how == How::Leaps { 0.35 } else { 0.46 } { let k = (0..8).max_by(|a, b| apart(was[*a], now[*a]).total_cmp(&apart(was[*b], now[*b]))).unwrap(); bad.push(format!("{name}: {} {most:.2} m in a step at {:.2}", ["hips", "neck", "head", "hand l", "hand r", "foot l", "foot r", ""][k], v.part())); }
                    alike = if most < 0.02 { alike + 1 } else { 0 };
                    assert!(alike < 3, "{name}: he stands still at {:.2}", v.part());
                    rests += (3..7).filter(|k| apart(was[*k], now[*k]) < 1e-3).count();
                }
                before = Some(now);
                // As he is drawn: ankles and knees, elbows and hands, bent to those places.
                let spine = [0, 1, 2].map(|k| (body.neck[k] - body.hips[k]) / apart(body.neck, body.hips));
                for k in 0..2 {
                    let side = if k == 0 { -1.0 } else { 1.0 };
                    let hip = [0, 1, 2].map(|n| body.hips[n] + body.across[0][n] * side * 0.095);
                    let shoulder = [0, 1, 2].map(|n| body.neck[n] + body.across[1][n] * side * 0.173 - spine[n] * 0.075);
                    let (mut foot, mut hand) = (body.foot[k], body.hand[k]);
                    let knee = super::super::figure::people::bend(hip, &mut foot, 0.43, 0.42, body.knee_to[k]);
                    let elbow = super::super::figure::people::bend(shoulder, &mut hand, 0.29, 0.3, body.elbow_to[k]);
                    let mut held = |at: [f32; 3], end: [f32; 3], what: &str| {
                        // Low over the ground or on the thing it carries him: then the limb has to come so far.
                        let rests = before.is_some() && (at[1] < 0.1 || (at[1] - high).abs() < 0.1 && (0.0..0.2).contains(&at[2]));
                        if rests && apart(at, end) >= 0.03 { bad.push(format!("{name}: the {what} {k} comes {:.2} m short at {:.2}", apart(at, end), v.part())); }
                    };
                    if c.over.takes_over(v.part()) >= 1.0 {
                        held(body.foot[k], foot, "foot");
                        held(body.hand[k], hand, "hand");
                        for (what, p, thick) in [("foot", foot, 0.05), ("knee", knee, 0.05), ("elbow", elbow, 0.03), ("hand", hand, 0.02), ("head", body.head, 0.11), ("hips", body.hips, 0.09)] {
                            let q = c.world(p);
                            let inside = b.blocks.iter().filter(|w| w.solid == Solid::Wall).any(|w| q[1] > w.y[0] - thick && q[1] < w.y[1] + if what == "foot" { 0.06 } else { 0.0 } && (0..2).all(|k| q[k * 2] > w.lo[k] - thick * 0.4 && q[k * 2] < w.hi[k] + thick * 0.4));
                            if inside { bad.push(format!("{name}: {what} {k} in the wall at {:.2}: {p:.2?}, {:.2} m up", v.part(), q[1] - floor)); }
                        }
                    }
                }
                b.act_unseen(&[StepInput::hold(&["w"], 1)]).unwrap();
            }
            assert!(rests > 6, "{name}: hands and feet rest {rests} times");
            assert_eq!(b.player().flies > 0, how == How::Leaps, "{name}");
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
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
        assert_eq!(falls(5.2, &["w"]).0, Some(Lands::Rolls));
        assert_eq!(falls(5.2, &[]).0, Some(Lands::Hard));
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
            // The end of the rifle goes farthest, when he throws it on his back.
            assert!(now.len() == before.len() && most < 0.7, "step {step}: {most} m at once, {:?}", b.player().lands);
            let me = b.player();
            let head = me.y + TALL[me.stance] - me.dips();
            assert!((head - 0.32..head + 0.02).contains(&face[1]) && (face[0] - me.x).hypot(face[2] - me.z) < 0.16, "step {step}: the face at {face:?}, the head up to {head}");
            before = now;
        }
    }
}
