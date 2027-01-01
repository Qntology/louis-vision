//! People put into the picture for a moment, to teach the eyes and to ask them. In a match somebody is in one look of ten, and the eye had learned from
//! hardly a thousand people nearer than forty metres; those it passed over stood whole and clear before it.

use sandbox_world::rng::Rng;

use super::armour::Kit;
use super::world::{Battle, Fighter, LootKind};

/// Nearer than this and farther than that nobody is put, metres.
const REACH: [f32; 2] = [2.5, 110.0];
/// So far from anybody else.
const APART: f32 = 0.9;
/// To either side of the middle of the picture.
const ASIDE: f32 = 0.72;

impl Battle {
    /// Puts up to `many` of those who live before the camera, each at his own distance, turned, dressed and standing as it falls out, some of them half
    /// behind something. What comes back puts everybody where he was: [`Battle::as_before`].
    pub fn crowd(&mut self, many: usize, rng: &mut Rng) -> Vec<Fighter> {
        let before = self.fighters.clone();
        let eye = self.camera();
        let (mine, looks) = (self.fighters[self.me].y, self.looks());
        let mut left: Vec<usize> = (1..self.fighters.len()).filter(|&i| self.fighters[i].alive).collect();
        for _ in 0..many.min(left.len()) {
            let who = left.swap_remove(rng.below(left.len() as u32) as usize);
            for _ in 0..12 {
                let far = REACH[0] * (REACH[1] / REACH[0]).powf(rng.next_f32());
                let way = looks + (rng.next_f32() - 0.5) * 2.0 * ASIDE;
                let (x, z) = (eye[0] + way.sin() * far, eye[2] + way.cos() * far);
                // Near him on the floor he stands on, else on the ground.
                let feet = self.lies_at(x, z, if far < 12.0 { mine + 1.0 } else { self.land.height(x, z) + 0.6 });
                let hidden = self.blocked(eye, [x, feet + 1.2, z]);
                // Not into the player himself and not into one another.
                let taken = self.fighters.iter().enumerate().any(|(i, f)| i != who && f.alive && (f.x - x).hypot(f.z - z) < APART && (f.y - feet).abs() < 1.7);
                if taken || !self.is_free_at(x, z, feet) || feet < 0.0 || hidden && rng.below(6) != 0 {
                    continue;
                }
                let stance = [0, 0, 0, 1, 1, 2][rng.below(6) as usize];
                let (vest, helmet) = (rng.below(4) as u8, rng.below(4) as u8);
                let f = &mut self.fighters[who];
                (f.x, f.y, f.z, f.yaw, f.stance, f.pitch) = (x, feet, z, rng.next_f32() * std::f32::consts::TAU, stance, (rng.next_f32() - 0.5) * 0.3);
                (f.raised, f.legs.set) = (if rng.below(2) == 0 { 1.0 } else { 0.0 }, false);
                f.lean = if stance < 2 && rng.below(4) == 0 { [-1.0, 1.0][rng.below(2) as usize] } else { 0.0 };
                f.gone = rng.next_f32() * 9.0;
                for (kind, level) in [(LootKind::Vest, vest), (LootKind::Helmet, helmet)] {
                    f.puts(kind, (level > 0).then(|| Kit::new(kind, level)));
                }
                break;
            }
        }
        before
    }

    pub fn as_before(&mut self, before: Vec<Fighter>) {
        self.fighters = before;
    }
}
