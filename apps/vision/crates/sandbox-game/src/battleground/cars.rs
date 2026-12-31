//! Cars beside the roads, where the rules are like the official ones. `f` gets in and out, `w` and `s` drive, `a` and `d` steer, `Space`
//! brakes. A car gathers speed as one was seen to (docs/battleground_frames.md of the benchmark repository): 74 km/h after six
//! seconds, 102 after twelve, at most 111 on a road. Bots do not drive; of 258,743 of the real ones seven did. They make no sound yet,
//! and shots go through them.

use sandbox_world::rng::Rng;

use super::land::{Cover, Land};
use super::world::Battle;
use super::{StepInput, MAX_DY, RAD_PER_COUNT, STEP_S};

/// How many stand on Sanhok's roads.
const CARS: usize = 48;
/// Metres a second and, at a stand, metres a second more each second.
const TOP: f32 = 34.0;
const PULLS: f32 = 5.0;
/// The part of the speed that is left off the road.
const OFF_ROAD: f32 = 0.85;
/// From so near one gets in.
pub const REACH_M: f32 = 3.2;

#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    /// Metres a second, backwards below nothing.
    pub speed: f32,
}

pub(super) fn park(land: &Land, seed: u64, free: impl Fn(f32, f32) -> bool) -> Vec<Car> {
    let mut dice = Rng::new(seed ^ 0x6361_7273);
    let place = |dice: &mut Rng| (dice.range_f32(40.0, land.size - 40.0), dice.range_f32(40.0, land.size - 40.0), dice.range_f32(-3.1, 3.1));
    (0..60_000).map(|_| place(&mut dice)).filter(|(x, z, _)| land.cover(*x, *z) == Cover::Road && land.height(*x, *z) > 1.0 && free(*x, *z)).take(CARS).map(|(x, z, yaw)| Car { x, z, yaw, speed: 0.0 }).collect()
}

impl Battle {
    /// The car the player could get into.
    pub fn car_near(&self) -> Option<usize> {
        let me = self.player();
        let far = |c: &Car| (c.x - me.x).hypot(c.z - me.z);
        (self.drives.is_none() && self.air.is_none()).then(|| (0..self.cars.len()).filter(|i| far(&self.cars[*i]) < REACH_M && (0..self.players()).all(|k| k == self.me || !self.fighters[k].alive || self.drives_of(k) != Some(*i))).min_by(|a, b| far(&self.cars[*a]).total_cmp(&far(&self.cars[*b]))))?
    }

    pub(super) fn drive(&mut self, input: &StepInput, i: usize) {
        self.turn_map(input);
        (self.aiming, self.aims_for) = (false, 0);
        let mut car = self.cars[i];
        let road = self.land.cover(car.x, car.z) == Cover::Road;
        let top = TOP * if road { 1.0 } else { OFF_ROAD };
        car.speed += if input.has("Space") {
            -car.speed.signum() * (9.0 * STEP_S).min(car.speed.abs())
        } else if input.has("w") {
            PULLS * (1.0 - car.speed / top) * STEP_S
        } else if input.has("s") {
            if car.speed > 0.0 { -8.0 * STEP_S } else { -PULLS * 0.5 * (1.0 + car.speed / 8.0).max(0.0) * STEP_S }
        } else {
            -car.speed * 0.25 * STEP_S
        };
        // The faster, the less it turns.
        let steer = f32::from(input.has("d")) - f32::from(input.has("a"));
        let by = steer * (car.speed / 5.0).clamp(-1.0, 1.0) * 1.3 / (1.0 + car.speed.abs() / 12.0) * STEP_S;
        car.yaw += by;
        let (x, z) = (car.x + car.yaw.sin() * car.speed * STEP_S, car.z + car.yaw.cos() * car.speed * STEP_S);
        let round = |r: f32| (0..8).map(move |k| (x + (k as f32 * 0.785).sin() * r, z + (k as f32 * 0.785).cos() * r));
        let rises = self.land.height(x, z) - self.land.height(car.x, car.z);
        if !self.land.swims(x, z) && rises < 1.2 * (car.speed.abs() * STEP_S).max(1e-3) && round(0.9).all(|(a, b)| self.free(a, b)) {
            (car.x, car.z) = (x, z);
        } else {
            // Against something: a hard stop hurts.
            let hard = car.speed.abs();
            car.speed *= -0.15;
            if hard > 14.0 {
                self.fighters[self.me].health = (self.fighters[self.me].health - (hard - 14.0) * 2.0).max(1.0);
            }
        }
        self.cars[i] = car;
        let y = self.land.height(car.x, car.z);
        let me = &mut self.fighters[self.me];
        self.tally.walked += (car.x - me.x).hypot(car.z - me.z);
        (me.x, me.y, me.z) = (car.x, y, car.z);
        me.yaw += by + input.dx as f32 * RAD_PER_COUNT;
        me.pitch = (me.pitch - input.dy.clamp(-MAX_DY, MAX_DY) as f32 * RAD_PER_COUNT).clamp(-1.3, 1.3);
        if self.pressed(input, "f") {
            self.get_out(i);
        }
    }

    fn get_out(&mut self, i: usize) {
        let car = self.cars[i];
        self.drives = None;
        // Health lost by speed as one player measured it: nothing up to 30 km/h, a third at 50, two thirds at 60.
        let kmh = car.speed.abs() * 3.6;
        let harm = ((kmh - 34.0) * 2.7).clamp(0.0, 100.0);
        let spots = (0..60).map(|k| (k as f32 * 1.1, 1.6 + k as f32 * 0.08)).map(|(a, r)| (car.x + a.sin() * r, car.z + a.cos() * r));
        let (x, z) = spots.into_iter().find(|(x, z)| self.free(*x, *z)).unwrap_or((car.x, car.z));
        let y = self.land.height(x, z);
        let me = &mut self.fighters[self.me];
        (me.x, me.y, me.z) = (x, y, z);
        me.health -= harm;
        if me.health <= 0.0 {
            self.fall(self.me, super::DeathCause::Shot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::player::read_signs;
    use super::super::{Battle, BattleConfig, StepInput};
    use super::*;

    fn in_a_car() -> Battle {
        let mut game = Battle::new(5, BattleConfig { bots: 1, ..BattleConfig::official_like() });
        game.clear_field();
        game.air = None;
        game.cars = vec![Car { x: 2000.0, z: 500.0, yaw: 0.0, speed: 0.0 }];
        game.stand(0, (2001.5, 500.0), 0);
        game
    }

    #[test]
    fn it_gathers_speed_as_the_one_that_was_watched() {
        let mut game = in_a_car();
        assert!(read_signs(&game.frame()).can_drive);
        game.act(&[StepInput::hold(&["f"], 1), StepInput::wait(1)]).unwrap();
        let kmh = |g: &Battle| g.cars[0].speed * 3.6;
        game.act(&[StepInput::hold(&["w"], 180)]).unwrap();
        // Off the road: 74 km/h were read after six seconds.
        assert!((60.0..80.0).contains(&kmh(&game)), "{}", kmh(&game));
        let signs = read_signs(&game.frame());
        assert!(signs.speed.is_some_and(|s| (s as f32 - kmh(&game)).abs() < 1.5), "{signs:?}");
        game.act(&[StepInput::hold(&["Space"], 120), StepInput::hold(&["f"], 1)]).unwrap();
        assert!(game.drives.is_none() && game.player().health == 100.0 && game.player().z > 560.0);
    }

    #[test]
    fn who_jumps_out_at_full_speed_pays_for_it() {
        let mut game = in_a_car();
        game.act(&[StepInput::hold(&["f"], 1), StepInput::hold(&["w"], 150), StepInput::hold(&["w", "f"], 1)]).unwrap();
        assert!(game.player().health < 60.0);
    }

    #[test]
    fn a_big_island_has_cars_on_its_roads() {
        let game = Battle::new(6, BattleConfig::official_like());
        assert!(game.cars.len() > 30, "{}", game.cars.len());
    }
}
