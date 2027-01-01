//! The player and the drone that follows him (drone_follow.rs). He sends it up when somebody may be near, and it stays behind him while he keeps his rifle.
//! What its two cameras know of how far everything is he gets by a glance: he has one screen, so he puts its picture there for a third of a second, in which
//! he sees nothing of his own, and takes it away again. In that time it has shown two pictures from two places of its weaving. From them he has what stands
//! about him, before him and to both sides, without the steps aside and the turns that his own two looks take: for the rules of cover a place more or a
//! better one, and nothing else. It is off unless a trial word asks for it: `follow-sight`, or `follow-hum` for a drone that only follows, to tell what its
//! hum costs from what its sight is worth.
//!
//! He decides by nothing but pictures, by where the drone says it is beside him, as wrong as that is ([`super::super::follow_sight`]), and by the plate of the
//! box on its picture, which is there as long as the drone is.

use super::super::drone_follow::{KEY, SHOWS};
use super::super::cover_sense::Stood;
use super::super::drone_signs::read_box;
use super::super::follow_sight::{glances, his_view, of_a_glance, Shown};
use super::*;

/// From one picture of a glance to the other.
const BETWEEN: u32 = 9;
/// Steps till it is up behind him, and till it has swung after a turn of his.
const RISES: u64 = 55;
const SWINGS: u32 = 16;
/// He looks again from elsewhere, or after so long.
const ELSEWHERE_M: f32 = 1.5;
const AGAIN: u64 = 10 * STEPS_PER_S as u64;
/// Nobody heard nor seen for so long: it comes home.
const QUIET: u64 = 40 * STEPS_PER_S as u64;
/// So many seconds after he heard or saw somebody he still looks for something to be behind.
const SEEKS_S: f32 = 15.0;
/// To the sides he looks so far round.
const ASIDE: f32 = 1.15;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Did {
    pub sent: u32,
    pub glances: u32,
    /// Steps in which its picture was on his screen and not his own.
    pub away: u32,
    /// Places to hide that a glance added, and glances that showed nothing.
    pub places: u32,
    pub blind: u32,
    pub ms: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Glance {
    #[default]
    No,
    /// The next picture is its first, or its second.
    First(u64),
    Second(u64),
}

#[derive(Clone, Debug, Default)]
pub struct Follower {
    /// He takes its depth; else it only follows.
    sees: bool,
    /// Since when it is up.
    up: Option<u64>,
    glance: Glance,
    shown: Vec<Shown>,
    /// Where he stood at the last one, and when.
    glanced: Option<([f32; 2], u64)>,
    danger_at: u64,
    pub did: Did,
}

impl Follower {
    pub fn by_trial() -> Option<Box<Self>> {
        let sees = on_trial("follow-sight");
        (sees || on_trial("follow-hum")).then(|| Box::new(Follower { sees, ..Follower::default() }))
    }
}

impl Survivor {
    /// For drills: he may use one, and its depth or only its company.
    pub fn is_followed(&mut self, sees: Option<bool>) {
        self.follower = sees.map(|sees| Box::new(Follower { sees, ..Follower::default() }));
    }

    pub fn has_a_follower(&self) -> bool {
        self.follower.is_some()
    }

    pub fn followed_did(&self) -> Did {
        self.follower.as_ref().map_or(Did::default(), |f| f.did)
    }

    /// Its picture is on his screen: what is to be seen in it is not before him.
    pub(super) fn glances_now(&self) -> bool {
        self.follower.as_ref().is_some_and(|f| f.glance != Glance::No)
    }

    /// The pictures of both its cameras, if its picture is on the screen, and where it says it is. Nothing else of the island is asked for.
    pub(super) fn takes_its_pictures(&mut self, game: &Battle) {
        let Some(f) = self.follower.as_mut().filter(|f| f.glance != Glance::No) else { return };
        let begun = Instant::now();
        // The second pair of pictures is for the second moment only.
        if let Some(s) = glances(game, matches!(f.glance, Glance::Second(_))) {
            f.shown.push(s);
        }
        f.did.ms += begun.elapsed().as_secs_f32() * 1000.0;
    }

    /// Sends it up, calls it back, and looks through it. Some: that is all he does now.
    pub(super) fn minds_his_drone(&mut self, frame: &GameFrame, signs: &Signs) -> Option<Vec<StepInput>> {
        let now = self.now;
        let danger = self.danger().is_some_and(|d| d.2 < 1.0) || signs.hurt || self.sounds.belief(NoiseKind::Shot, now).is_some_and(|b| b.age < 1.0 && b.metres < 200.0);
        let fits = signs.mag.is_some() && !self.indoors && !signs.map_open && signs.aloft.is_none() && signs.speed.is_none() && !signs.can_drive;
        let free = !self.flies_now() && self.rooms.task.is_none() && !self.holds_the_box();
        let has = self.hands.pack.drone > 0;
        let f = self.follower.as_mut()?;
        if danger {
            f.danger_at = now;
        }
        match f.glance {
            Glance::First(_) => {
                if read_box(frame).is_none() {
                    // No picture from it: it is gone, and his own is there again.
                    (f.glance, f.up) = (Glance::No, None);
                    f.did.blind += 1;
                    f.shown.clear();
                    return None;
                }
                // His own picture has been gone for the one step of the key.
                f.glance = Glance::Second(now.saturating_sub(1));
                self.meant = 0.0;
                return Some(vec![StepInput::wait(BETWEEN)]);
            }
            Glance::Second(since) => {
                f.glance = Glance::No;
                f.did.away += (now - since) as u32 + 1;
                let there = read_box(frame).is_some();
                if there { self.learns_by_a_glance() } else { f.up = None }
                self.meant = 0.0;
                return there.then(|| vec![StepInput::hold(&[SHOWS], 1)]);
            }
            Glance::No => {}
        }
        if !free || !fits {
            return None;
        }
        if f.up.is_none() && has && now < f.danger_at + 60 && f.danger_at > 0 {
            f.up = Some(now);
            f.did.sent += 1;
            self.meant = 0.0;
            // One hand throws it up. What stands about him he does not know better for waiting.
            return Some(vec![StepInput::hold(&[KEY], 1)]);
        }
        if f.up.is_some() && !danger && now > f.danger_at + QUIET {
            f.up = None;
            return Some(vec![StepInput::hold(&[KEY], 1)]);
        }
        // Nothing to be behind yet, and somebody may come: now it is up, and shows what he has not found with his own steps.
        let way = self.danger().filter(|d| d.2 < SEEKS_S).map(|d| d.0).or_else(|| self.sounds.belief(NoiseKind::Shot, now).filter(|b| b.age < SEEKS_S && b.metres < 120.0).map(|b| b.at));
        let bare = !self.behind.is_busy() && self.behind.any() && (self.third || self.chest) && !self.shown.iter().any(|s| s.kind == SightKind::Person);
        if let Some(way) = way.filter(|_| bare && self.may_glance()) {
            self.behind.seeks_again(way);
            return Some(self.begins_a_glance(signs.heading?, way));
        }
        None
    }

    /// Whether a glance would tell him something: it is up, and he has not had one from here.
    pub(super) fn may_glance(&self) -> bool {
        let at = self.behind.stands_at();
        let close = self.sounds.beliefs(NoiseKind::Steps, self.now).iter().any(|b| b.metres < 9.0 && b.age < 1.0);
        !close && self.follower.as_ref().is_some_and(|f| {
            f.sees && f.glance == Glance::No && f.up.is_some_and(|up| self.now > up + RISES) && f.glanced.is_none_or(|(p, when)| (p[0] - at[0]).hypot(p[1] - at[1]) > ELSEWHERE_M || self.now > when + AGAIN)
        })
    }

    /// It has been from here, a moment ago.
    pub(super) fn has_glanced(&self) -> bool {
        self.follower.as_ref().and_then(|f| f.glanced).is_some_and(|(_, when)| self.now < when + 12)
    }

    /// He turns there, so that it looks there too, and puts its picture on his screen.
    pub(super) fn begins_a_glance(&mut self, yaw: f32, way: f32) -> Vec<StepInput> {
        let (at, now) = (self.behind.stands_at(), self.now);
        let mut act = Vec::new();
        self.stand(&mut act);
        let off = turn_between(yaw, way);
        // It sees half of the world: only what lies behind him has to be turned to.
        if off.abs() > 0.6 || self.pitch.abs() > 0.1 {
            act.extend(self.aim(off, -self.pitch));
            act.push(StepInput::wait(SWINGS));
        }
        act.push(StepInput::hold(&[SHOWS], 1));
        if let Some(f) = self.follower.as_mut() {
            f.shown.clear();
            (f.glance, f.glanced) = (Glance::First(now), Some((at, now)));
            f.did.glances += 1;
        }
        self.meant = 0.0;
        act
    }

    fn learns_by_a_glance(&mut self) {
        let Some(f) = self.follower.as_mut() else { return };
        let begun = Instant::now();
        let shown = std::mem::take(&mut f.shown);
        let (yaw, now) = (self.faces.unwrap_or(0.0), self.now);
        let stance = if self.lies { 2 } else { usize::from(self.low) };
        let stood = Stood { third: false, chest: true, stance, pitch: 0.0, focal: 512.0 };
        let foe = self.behind.seen_foe(now);
        let before = self.behind.covers.places.len();
        let mut any = false;
        // Straight on last: what two of them show stays as that one has it.
        let all = of_a_glance(&shown);
        for (off, all) in [ASIDE, -ASIDE, 0.0].into_iter().filter_map(|off| all.as_ref().map(|a| (off, a))) {
            let (depth, picture) = his_view(all, stance, off);
            if let Some(seen) = super::super::cover_sense::reads_a_depth(depth, &picture, &stood) {
                any = true;
                self.behind.covers.looked(&seen, yaw + off, &stood, now, &[], foe);
            }
        }
        let more = self.behind.covers.places.len().saturating_sub(before) as u32;
        if let Some(f) = self.follower.as_mut() {
            f.glanced = f.glanced.map(|g| (g.0, now));
            f.did.places += more;
            f.did.blind += u32::from(!any);
            f.did.ms += begun.elapsed().as_secs_f32() * 1000.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::BattleConfig;
    use super::*;

    /// Without a word he has none, and by the published rules not even with one.
    #[test]
    fn nobody_is_followed_who_has_not_asked_for_it() {
        assert!(!Survivor::of(&BattleConfig::field()).has_a_follower());
        assert!(!Survivor::of(&BattleConfig::official_close()).has_a_follower());
    }

    /// He sends it up when he has heard a shot, glances, and in that time has nothing of his own before his eyes; afterwards his own picture is there again.
    #[test]
    fn a_glance_costs_his_own_picture_for_a_third_of_a_second_and_no_more() {
        use super::super::super::cover_drills::{set_at_cover, Begins};
        use super::super::{play_on, Told};
        let config = BattleConfig { bots: 1, like: false, ..BattleConfig::field() };
        let (mut b, _) = (981_101..).find_map(|s| set_at_cover(s, config, super::super::super::Level::High, Begins { beside: 3.0, told: false, after_s: 0.0 }).ok()).unwrap();
        b.fighters[1].lets_him_stand();
        (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (1, super::super::super::drone::LASTS);
        let mut p = Survivor::of(&b.config);
        p.thinks = 2;
        p.is_followed(Some(true));
        p.has_heard_a_shot(b.fighters[0].yaw, 40.0);
        let (mut longest, mut since) = (0, None::<u64>);
        let told = Told { people: true, things: true, ways: true, sounds: true };
        while b.step < 300 {
            let until = b.step + 1;
            play_on(&mut b, &mut p, &mut super::super::super::senses::Numb, until, told, false).unwrap();
            since = if b.player().kit.pack.shows { since.or(Some(b.step)) } else { None };
            longest = longest.max(since.map_or(0, |s| b.step - s));
        }
        let did = p.followed_did();
        assert!(did.sent == 1 && did.glances >= 1 && !b.player().kit.pack.flies, "{did:?}");
        assert!(longest <= 16 && did.away <= 40 * did.glances, "{longest} {did:?}");
    }

    /// Its picture goes through the same gate as any other of a drone: nobody in it stands before him. And who is blinded has nothing from it.
    #[test]
    fn whom_its_picture_shows_does_not_stand_before_him_and_the_blinded_has_nothing_from_it() {
        use super::super::super::follow_sight::{glances, sets};
        let mut b = (981_401..).find_map(|s| sets(s, true, 0.0)).unwrap();
        let mut p = Survivor::of(&b.config);
        p.is_followed(Some(true));
        assert!(!p.looks_from_above(&b.frame()));
        b.act_unseen(&[StepInput::hold(&[SHOWS], 1)]).unwrap();
        assert!(p.looks_from_above(&b.frame()), "the plate on it says whose picture it is");
        assert!(glances(&b, true).is_some());
        b.fighters[0].blind = 60;
        assert!(glances(&b, true).is_none());
        // While he has asked for it, it may be the drone's, whatever is on it.
        p.follower.as_mut().unwrap().glance = Glance::First(0);
        b.fighters[0].blind = 0;
        b.act_unseen(&[StepInput::hold(&[SHOWS], 1)]).unwrap();
        assert!(p.looks_from_above(&b.frame()));
    }

    /// The picture of the drone is not what stands before him.
    #[test]
    fn while_he_glances_he_sees_nobody() {
        let mut p = Survivor::default();
        p.is_followed(Some(true));
        assert!(!p.glances_now());
        p.follower.as_mut().unwrap().up = Some(0);
        p.now = 400;
        p.faces = Some(0.0);
        assert!(p.may_glance());
        p.begins_a_glance(0.0, 0.0);
        assert!(p.glances_now() && !p.may_glance());
    }
}
