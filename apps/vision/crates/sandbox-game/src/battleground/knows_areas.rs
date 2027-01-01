//! The player fills its chart of dangerous and of empty places (areas.rs) with what it sees and hears, and goes by it.

use super::super::areas::How;
use super::*;

/// By what part of the distance the ear is wrong, and the eye that knows a figure's place and not how far off he stands.
const EAR: f32 = 0.35;
const EYE: f32 = 0.5;
/// A house is taken for so many metres farther off for every metre of danger on the way to it, and for the danger about it.
const ROUND_IT: f32 = 1.5;
const HOUSE_IN_DANGER: f32 = 90.0;

impl Survivor {
    /// Where on the island it is by the map and by its own steps since, in metres.
    pub(super) fn on_the_island(&self) -> Option<[f32; 2]> {
        let at = self.behind.stands_at();
        self.began_at.map(|b| [b[0] + at[0], b[1] + at[1]])
    }

    pub(super) fn learns_of_areas(&mut self, signs: &Signs, look: &Look) {
        let Some((me, yaw)) = self.on_the_island().zip(signs.heading) else { return };
        let now = self.now;
        for kind in [NoiseKind::Shot, NoiseKind::Steps, NoiseKind::Reload] {
            // Only what is new: an old belief is on the chart already.
            for b in self.sounds.beliefs(kind, now).into_iter().filter(|b| b.age < 0.7 && b.sure > 0.5) {
                let (far, rough) = if kind == NoiseKind::Shot { self.both_heard(me, b.at, b.metres) } else { None }.unwrap_or((b.metres, EAR));
                self.areas.somebody(me, b.at, far, rough, b.sure, How::Heard, now);
            }
        }
        if signs.map_open {
            return;
        }
        let people: Vec<f32> = look.sights.iter().filter(|s| s.kind == SightKind::Person).map(|s| s.right).collect();
        for right in &people {
            let far = self.heard_at(yaw + right).unwrap_or(40.0);
            self.areas.somebody(me, yaw + right, far, EYE, 0.8, How::Seen, now);
        }
        for (i, open) in look.ways.iter().enumerate().step_by(3) {
            let right = self.way_at(i);
            if people.iter().chain(look.maybe.iter().map(|s| &s.right)).all(|p| (p - right).abs() > 0.1) {
                self.areas.nobody(me, yaw + right, *open, now);
            }
        }
        if now % 300 < 20 {
            self.areas.grows_old(now);
        }
    }

    /// The way to the most dangerous place it knows of near by: against that side it hides when nobody is before it.
    pub(super) fn worst_way(&self) -> Option<f32> {
        let me = self.on_the_island().filter(|_| on_trial("minds-areas"))?;
        self.areas.worst(self.now).into_iter().map(|(p, _)| [p[0] - me[0], p[1] - me[1]]).find(|v| (15.0..150.0).contains(&v[0].hypot(v[1]))).map(|v| v[0].atan2(v[1]))
    }

    /// For the log: of the most dangerous places how many truly have somebody within two squares, and of places as far off to three other sides how many;
    /// of the empty ones how many have somebody in them; and by how much it is wrong about where it is.
    pub(super) fn areas_truly(&self, game: &Battle) -> String {
        let me = game.player();
        let somebody = |p: [f32; 2], within: f32| game.others().any(|f| f.alive && (f.x - p[0]).hypot(f.z - p[1]) < within);
        // One square of every stretch, or one shot would be asked for many times.
        let mut asked: Vec<[f32; 2]> = Vec::new();
        for (p, _) in self.areas.worst(self.now) {
            if asked.len() < 4 && asked.iter().all(|q| (q[0] - p[0]).hypot(q[1] - p[1]) > 40.0) {
                asked.push(p);
            }
        }
        let here = self.on_the_island().unwrap_or([me.x, me.z]);
        let turned = |p: &[f32; 2], k: i32| { let (x, z) = (p[0] - here[0], p[1] - here[1]); let (s, c) = (k as f32 * PI / 2.0).sin_cos(); [here[0] + x * c - z * s, here[1] + x * s + z * c] };
        let worst = asked.iter().filter(|p| somebody(**p, 16.0)).count();
        let other: usize = (1..4).map(|k| asked.iter().filter(|p| somebody(turned(p, k), 16.0)).count()).sum();
        let empty = self.areas.empty(self.now);
        let wrong = empty.iter().filter(|p| somebody(**p, super::super::areas::SQUARE / 2.0)).count();
        format!("worst {worst}/{} elsewhere {other}/{} empty {wrong}/{} off {:.1} m", asked.len(), asked.len() * 3, empty.len(), (here[0] - me.x).hypot(here[1] - me.z))
    }
}

/// Metres that the danger on the way to a house and about it is worth.
pub(super) fn dreads(areas: &super::super::areas::Areas, from: [f32; 2], house: [f32; 2], now: u64) -> f32 {
    areas.costs(from, house, now) * ROUND_IT + areas.threat(house, now) * HOUSE_IN_DANGER
}
