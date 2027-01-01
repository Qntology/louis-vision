//! How the rounds of each class fly, with `parts_fit`: how fast they still are, how far they have fallen and what they still do. By the rules of the official
//! game all of them slow down by one table and hurt by another (real.rs). Every source stands in gun_rules.md beside the notes of the lap.

use super::fitting::CALIBRES;
use super::real;
use super::world::Battle;

const GRAVITY: f32 = 9.81;
const EVERY_M: f32 = 100.0;

#[derive(Clone, Copy, Debug)]
pub struct Flies {
    /// Metres a second at the muzzle and after every hundred metres.
    speeds: [f32; 6],
    /// Where the sights and the bullet meet. Assumed: a hundred metres as in every other match, and fifty for the slow one, whose reach is 65.
    right_at: f32,
}

/// By the number of the gun. Published are the speeds at the muzzle; what is left of them on the way:
pub const FLIES: [Flies; CALIBRES] = [
    // The table of every other match, which is that of this round.
    Flies { speeds: [880.0, 780.0, 686.0, 599.0, 519.0, 443.0], right_at: 100.0 },
    // A maker's table for 8 g at 716 m/s: 633, 556 and 486 after 100, 200 and 300 yards. The last two are carried on from there.
    Flies { speeds: [715.0, 626.0, 543.0, 467.0, 400.0, 350.0], right_at: 100.0 },
    // A maker's table for 15 g at 259 m/s: 240 after 100 yards. All behind that is carried on.
    Flies { speeds: [260.0, 239.0, 221.0, 205.0, 191.0, 178.0], right_at: 50.0 },
    // A maker's table for 9.7 g: of the speed 0.929, 0.861 and 0.795 are left after 100, 200 and 300 yards. The last two are carried on.
    Flies { speeds: [823.0, 759.0, 698.0, 640.0, 584.0, 530.0], right_at: 100.0 },
];

impl Flies {
    pub fn of(gun: u8) -> &'static Flies {
        &FLIES[gun as usize % CALIBRES]
    }

    pub fn speed(&self, gone: f32) -> f32 {
        let (i, part) = ((gone / EVERY_M) as usize, (gone / EVERY_M).fract());
        if i + 1 >= self.speeds.len() { self.speeds[self.speeds.len() - 1] } else { self.speeds[i] + (self.speeds[i + 1] - self.speeds[i]) * part }
    }

    /// Seconds to a place so far away.
    pub fn time(&self, far: f32) -> f32 {
        let n = (far / 10.0).ceil().max(1.0);
        (0..n as u32).map(|k| far / n / self.speed((k as f32 + 0.5) * far / n)).sum()
    }

    /// Metres it has fallen there below the line of the barrel.
    pub fn falls(&self, far: f32) -> f32 {
        GRAVITY / 2.0 * self.time(far).powi(2)
    }

    /// So much higher than it looks the gun shoots, for each metre of the way.
    pub fn zeroed(&self) -> f32 {
        self.falls(self.right_at) / self.right_at
    }

    /// Metres to aim above a place so far away; nearer than where the sights are right it is below it.
    pub fn hold_over(&self, far: f32) -> f32 {
        self.falls(far) - self.zeroed() * far
    }

    /// What is left of the harm of a round: as much as of its speed. Assumed: what it does goes with more than its energy, and its energy goes with the square.
    pub fn harm_left(&self, gone: f32) -> f32 {
        self.speed(gone) / self.speeds[0]
    }
}

impl Battle {
    /// How the rounds of somebody fly. None: by the rules of every other match.
    pub(super) fn flies(&self, i: usize) -> Option<&'static Flies> {
        self.config.parts_fit.then(|| Flies::of(self.fighters[i].gun))
    }
}

/// Seconds to a place, and metres to hold over it, by the one rule or the other.
pub fn flight_s(flies: Option<&Flies>, far: f32) -> f32 {
    flies.map_or_else(|| real::flight_s(far), |f| f.time(far))
}

pub fn hold_over(flies: Option<&Flies>, far: f32) -> f32 {
    flies.map_or_else(|| real::hold_over(far), |f| f.hold_over(far))
}

#[cfg(test)]
mod tests {
    use super::super::BattleConfig;
    use super::*;

    /// Of each gun: seconds to 50, 100 and 200 m, and centimetres fallen from the line of the barrel, reckoned beside the program from the speeds of the tables.
    const TABLE: [[(f32, f32, f32); 3]; CALIBRES] = [
        [(50.0, 0.0585, 1.7), (100.0, 0.1206, 7.1), (200.0, 0.2574, 32.5)],
        [(50.0, 0.0722, 2.6), (100.0, 0.1493, 10.9), (200.0, 0.3208, 50.5)],
        [(50.0, 0.1963, 18.9), (100.0, 0.4010, 78.9), (200.0, 0.8361, 342.9)],
        [(50.0, 0.0620, 1.9), (100.0, 0.1265, 7.8), (200.0, 0.2638, 34.1)],
    ];

    #[test]
    fn time_and_fall_are_those_of_the_tables() {
        for (gun, rows) in TABLE.iter().enumerate() {
            for (far, time, falls) in rows {
                let f = Flies::of(gun as u8);
                assert!((f.time(*far) / time - 1.0).abs() < 0.01 && (f.falls(*far) * 100.0 / falls - 1.0).abs() < 0.03, "gun {gun} at {far}: {} s, {} cm", f.time(*far), f.falls(*far) * 100.0);
            }
            assert!(Flies::of(gun as u8).hold_over(Flies::of(gun as u8).right_at).abs() < 1e-4);
        }
        // What makers print for a rifle that is right at a hundred yards: 16.5 cm low at two hundred and 60 at three hundred, with the sight 4 cm over the
        // barrel; how high theirs is they do not say, and it is a sixth of it that is between.
        let ak = Flies::of(1);
        for (far, low) in [(182.9f32, 0.165f32), (274.3, 0.605)] {
            let (near, sight) = (91.44, 0.04);
            let line = (ak.falls(near) + sight) / near;
            let below = ak.falls(far) + sight - line * far;
            assert!((below / low - 1.0).abs() < 0.2, "{far}: {below} and not {low}");
        }
    }

    /// A round on a bare field: when it has gone so far, and how high it is then over where it was fired.
    fn fired(gun: u8, far: f32, parts_fit: bool) -> (f32, f32, f32) {
        let mut b = Battle::new(5, BattleConfig { size_m: 800.0, bots: 1, like: false, parts_fit, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.stand(0, (400.0, 60.0), 0);
        b.stand(1, (30.0, 700.0), 0);
        let f = &mut b.fighters[0];
        (f.armed, f.gun, f.mag, f.yaw, f.pitch, f.y) = (true, gun, 5, 0.0, 0.0, f.y + 20.0);
        let from = f.eye();
        b.fire(0, 0.0);
        let mut was = (0.0, 0.0);
        for step in 1..200 {
            b.fly_bullets();
            let Some(at) = b.bullets.first().map(|q| q.where_it_is()) else { break };
            let now = (at[2] - from[2], at[1] - from[1]);
            if now.0 >= far {
                let part = (far - was.0) / (now.0 - was.0);
                return ((step as f32 - 1.0 + part) / 30.0, was.1 + (now.1 - was.1) * part, 0.0);
            }
            was = now;
        }
        panic!("gun {gun} never came {far} m far");
    }

    #[test]
    fn a_round_that_is_fired_flies_so() {
        for (gun, rows) in TABLE.iter().enumerate() {
            let flies = Flies::of(gun as u8);
            for (far, time, _) in rows {
                let (s, high, _) = fired(gun as u8, *far, true);
                assert!((s - time).abs() < 0.012 && (high + flies.hold_over(*far)).abs() < 0.02 + 0.1 * flies.falls(*far), "gun {gun} at {far}: {s} s, {high} m and not {}", -flies.hold_over(*far));
            }
        }
        // By the rules of every other match the short gun sends its rounds off at 400.
        assert!(fired(2, 100.0, false).0 < 0.29);
    }

    #[test]
    fn who_knows_his_gun_hits_with_it() {
        // Somebody who stands, and somebody who runs across: held and led as the gun asks for, and as if it were the carbine.
        let hits = |gun: u8, held: u8, far: f32, goes: f32| {
            let mut b = Battle::new(5, BattleConfig { size_m: 800.0, bots: 1, like: false, ..BattleConfig::field() });
            (b.config.like, b.goes_on, b.green) = (true, true, None);
            b.clear_field();
            b.stand(0, (400.0, 60.0), 0);
            b.stand(1, (400.0, 60.0 + far), 0);
            let f = Flies::of(held);
            (b.fighters[0].armed, b.fighters[0].gun, b.fighters[0].mag) = (true, gun, 5);
            let (eye, at) = (b.fighters[0].eye(), b.fighters[1].chest());
            (b.fighters[0].yaw, b.fighters[0].pitch) = ((goes * f.time(far) / far).atan(), ((at[1] + f.hold_over(far) - eye[1]) / far).atan());
            b.fire(0, 0.0);
            for _ in 0..60 {
                b.fighters[1].x += goes / 30.0;
                b.fly_bullets();
            }
            b.truth().hits
        };
        for gun in 0..4u8 {
            for (far, goes) in [(50.0, 0.0), (100.0, 0.0), (150.0, 0.0), (200.0, 0.0), (100.0, 4.7)] {
                assert_eq!(hits(gun, gun, far, goes), 1, "gun {gun} at {far} m, who goes {goes}");
            }
        }
        assert_eq!((hits(2, 0, 200.0, 0.0), hits(2, 0, 100.0, 4.7)), (0, 0), "held as a carbine the short gun misses");
    }

    #[test]
    fn what_is_left_of_the_harm_goes_with_the_speed() {
        for f in &FLIES {
            assert!(f.harm_left(0.0) == 1.0 && f.harm_left(50.0) > f.harm_left(200.0) && f.harm_left(900.0) > 0.4);
        }
        assert!(Flies::of(1).harm_left(200.0) < 0.8 && Flies::of(3).harm_left(200.0) > 0.84);
    }
}
