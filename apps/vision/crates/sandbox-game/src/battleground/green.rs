//! What grows between the trees: bushes one can stand behind or crouch in, and grass that hides who lies in it. It hides and does not
//! protect: rounds and feet go through it.
//!
//! What is drawn and what hides come from the same shapes, so nobody is seen by a bot who is not in its picture, and the other way
//! round. Who has just fired is shown through leaves and grass to both. How thick and how high things grow is ours; no number of another game is in it.

use sandbox_world::rng::{hash2, Rng};

use super::land::{Cover, Land};
use super::world::{walk_cells, Block, Solid, CELL};

/// Farther than this no blade of grass is drawn, and none hides: who lies there lies in the open for a scope. In the game this island
/// is like nobody official says how far it is; players name 50 to 300 m and the two who measured about 100. Assumed.
pub const GRASS_FAR: f32 = 100.0;
/// The outer tenth of a bush is ragged: one sees through it.
const DENSE: f32 = 0.9;
/// So many metres of leaves, or of grass, and nothing is seen behind them.
const LEAVES_M: f32 = 0.35;
const BLADES_M: f32 = 1.2;

#[derive(Clone, Copy, Debug)]
pub struct Plant {
    pub x: f32,
    pub z: f32,
    /// The ground at its foot.
    pub y: f32,
    pub r: f32,
    pub high: f32,
}

impl Plant {
    /// The middle of the shape and half its height: an egg that stands a little in the ground.
    pub fn egg(&self) -> (f32, f32) {
        (self.y + self.high * 0.45, self.high * 0.55)
    }

    pub fn holds(&self, p: [f32; 3]) -> bool {
        let (y, half) = self.egg();
        ((p[0] - self.x).powi(2) + (p[2] - self.z).powi(2)) / (self.r * self.r) + ((p[1] - y) / half).powi(2) < 1.0
    }

    /// Metres of the way from `a` to `b` inside of its dense part.
    fn on_the_way(&self, a: [f32; 3], b: [f32; 3]) -> f32 {
        let (y, half) = self.egg();
        let (r, half) = (self.r * DENSE, half * DENSE);
        let from = [(a[0] - self.x) / r, (a[1] - y) / half, (a[2] - self.z) / r];
        let d = [(b[0] - a[0]) / r, (b[1] - a[1]) / half, (b[2] - a[2]) / r];
        let dot = |p: [f32; 3], q: [f32; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
        let (dd, fd, ff) = (dot(d, d).max(1e-9), dot(from, d), dot(from, from) - 1.0);
        let under = fd * fd - dd * ff;
        if under <= 0.0 {
            return 0.0;
        }
        let (s, e) = (((-fd - under.sqrt()) / dd).clamp(0.0, 1.0), ((-fd + under.sqrt()) / dd).clamp(0.0, 1.0));
        (e - s) * ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
    }
}

/// Which crown a tree has: 0 round, 1 pointed in tiers, 2 fronds.
pub fn crown_of(land: &Land, b: &Block) -> u32 {
    let (x, z) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0);
    if land.cover(x, z) == Cover::Sand { 2 } else { u32::from(hash2(17, b.lo[0] as i32, b.lo[1] as i32) & 3 == 0) }
}

/// Whether there are leaves in a crown so far from its middle line (0 to 1 of its half width) and so high (-1 to 1 of its half height).
/// `clump`: 0 to 1, how full they are just there.
pub fn leaves_at(shape: u32, u: f32, up: f32, clump: f32) -> bool {
    match shape {
        // Wide below and pointed above, in tiers.
        1 => {
            let t = (1.0 - up) / 2.0;
            up.abs() < 1.0 && u.abs() < t * (0.72 + 0.28 * (t * 4.0).fract()) + 0.05
        }
        // Fronds that hang down from the top.
        2 => {
            let hangs = 0.75 - 1.3 * u * u;
            up < hangs + 0.22 && up > hangs - 0.25 - 0.5 * clump * u.abs()
        }
        _ => u * u + up * up < 0.8 + 0.2 * clump,
    }
}

/// Where a look or a round from `o` along `d` meets the leaves of a crown, whose box it enters after `near` metres.
pub fn meets_a_crown(land: &Land, o: [f32; 3], d: [f32; 3], b: &Block, near: f32, reach: f32) -> Option<f32> {
    let shape = crown_of(land, b);
    let (cx, cz, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
    let (middle, half) = ((b.y[0] + b.y[1]) / 2.0, (b.y[1] - b.y[0]) / 2.0);
    // Through the box from side to side it is never farther than this.
    let through = 2.0 * (2.0 * r * r + half * half).sqrt();
    (0..=(through / 0.12) as u32).map(|k| near + k as f32 * 0.12).take_while(|t| *t < reach).find(|t| {
        let p = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
        let u = (p[0] - cx).hypot(p[2] - cz) / r;
        u < 1.0 && leaves_at(shape, u, (p[1] - middle) / half, 0.5)
    })
}

#[derive(Debug)]
pub struct Green {
    seed: u64,
    pub plants: Vec<Plant>,
    pub grid: Vec<Vec<u32>>,
    cells: usize,
    /// Square metres under a roof, a bit each: nothing grows there.
    roofed: Vec<u64>,
    across: usize,
}

impl Green {
    /// With dice of its own: the island itself stays as it was.
    pub fn grow(seed: u64, land: &Land, blocks: &[Block], block_grid: &[Vec<u32>], cells: usize) -> Self {
        let mut dice = Rng::new(seed ^ 0x6772_6565_6e);
        let (mut plants, mut grid) = (Vec::new(), vec![Vec::new(); cells * cells]);
        let size = land.size;
        for _ in 0..(size * size / 70.0) as usize {
            let (x, z, what) = (dice.range_f32(3.0, size - 3.0), dice.range_f32(3.0, size - 3.0), dice.next_f32());
            let (r, high) = (dice.range_f32(0.6, 1.5), dice.range_f32(0.8, 1.9));
            let y = land.height(x, z);
            let chance = match land.cover(x, z) {
                _ if y < 0.5 => 0.0,
                Cover::Forest => 0.45,
                Cover::Field => 0.16,
                Cover::Village => 0.08,
                Cover::Sand => 0.03,
                Cover::Road => 0.0,
            };
            let cell = |v: f32| ((v / CELL).max(0.0) as usize).min(cells - 1);
            // Not into a house or a rock.
            let stands = |b: &Block| b.solid != Solid::Leaves && x > b.lo[0] - r && x < b.hi[0] + r && z > b.lo[1] - r && z < b.hi[1] + r;
            let free = || (cell(z - r)..=cell(z + r)).all(|cz| (cell(x - r)..=cell(x + r)).all(|cx| block_grid[cz * cells + cx].iter().all(|i| !stands(&blocks[*i as usize]))));
            if what >= chance || !free() {
                continue;
            }
            for cz in cell(z - r)..=cell(z + r) {
                for cx in cell(x - r)..=cell(x + r) {
                    grid[cz * cells + cx].push(plants.len() as u32);
                }
            }
            plants.push(Plant { x, z, y, r, high });
        }
        let across = size.ceil() as usize;
        let mut roofed = vec![0u64; across * across / 64 + 1];
        for b in blocks.iter().filter(|b| b.solid == Solid::Roof) {
            for z in b.lo[1].max(0.0) as usize..=(b.hi[1] as usize).min(across - 1) {
                for x in b.lo[0].max(0.0) as usize..=(b.hi[0] as usize).min(across - 1) {
                    roofed[(z * across + x) / 64] |= 1 << ((z * across + x) % 64);
                }
            }
        }
        Green { seed, plants, grid, cells, roofed, across }
    }

    fn under_a_roof(&self, x: f32, z: f32) -> bool {
        let (x, z) = (x.max(0.0) as usize, z.max(0.0) as usize);
        x < self.across && z < self.across && self.roofed[(z * self.across + x) / 64] >> ((z * self.across + x) % 64) & 1 == 1
    }

    /// How high the grass stands about a place, in patches. In public pictures from an eye near the ground the blades stand over it, and
    /// elsewhere they reach the knee; nobody has published a height, so these are assumed.
    pub fn grass(&self, land: &Land, x: f32, z: f32) -> f32 {
        let (low, high) = match land.cover(x, z) {
            Cover::Field => (0.22, 0.85),
            Cover::Forest => (0.2, 0.8),
            Cover::Village => (0.0, 0.12),
            Cover::Sand | Cover::Road => return 0.0,
        };
        if self.under_a_roof(x, z) {
            return 0.0;
        }
        let (u, v) = (x / 7.0, z / 7.0);
        let (iu, iv) = (u.floor(), v.floor());
        let at = |a: i32, b: i32| (hash2(self.seed ^ 21, iu as i32 + a, iv as i32 + b) & 255) as f32 / 255.0;
        let (fu, fv) = (u - iu, v - iv);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        low + (high - low) * mix(mix(at(0, 0), at(1, 0), fu), mix(at(0, 1), at(1, 1), fu), fv)
    }

    /// Whether leaves or grass hide `b` from an eye at `a`. Out of the bush one crouches in, one sees.
    pub fn hides(&self, land: &Land, a: [f32; 3], b: [f32; 3]) -> bool {
        let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
        let far = dx.hypot(dz);
        if far < 0.5 {
            return false;
        }
        let mut leaves = 0.0;
        let mut met: [u32; 8] = [u32::MAX; 8];
        let mut n = 0;
        walk_cells(&self.grid, self.cells, a[0], a[2], dx, dz, far, |ids, _| {
            for i in ids {
                if met.contains(i) {
                    continue;
                }
                let p = &self.plants[*i as usize];
                let long = if p.holds(a) { 0.0 } else { p.on_the_way(a, b) };
                if long > 0.0 {
                    met[n % 8] = *i;
                    n += 1;
                    leaves += long;
                }
            }
            leaves > LEAVES_M
        });
        if leaves > LEAVES_M {
            return true;
        }
        if far > GRASS_FAR {
            return false;
        }
        // Grass hides only where the look comes close to the ground: near him who stands low, or over a rise.
        let steps = (far / 0.4) as usize;
        let mut blades = 0.0;
        for k in 3..=steps {
            let t = k as f32 / steps.max(1) as f32;
            let (x, y, z) = (a[0] + dx * t, a[1] + (b[1] - a[1]) * t, a[2] + dz * t);
            if y - land.height(x, z) < 0.85 && y < land.height(x, z) + 0.95 * self.grass(land, x, z) {
                blades += 0.4;
                if blades > BLADES_M {
                    return true;
                }
            }
        }
        blades > BLADES_M
    }

    /// Bushes within `reach` of a place that hide somebody who crouches in them, the nearest first.
    pub fn near(&self, x: f32, z: f32, reach: f32) -> Vec<Plant> {
        let cell = |v: f32| ((v / CELL).max(0.0) as usize).min(self.cells - 1);
        let mut found: Vec<u32> = (cell(z - reach)..=cell(z + reach)).flat_map(|cz| (cell(x - reach)..=cell(x + reach)).flat_map(move |cx| self.grid[cz * self.cells + cx].iter().copied())).collect();
        found.sort_unstable();
        found.dedup();
        let far = |p: &Plant| (p.x - x).hypot(p.z - z);
        let mut found: Vec<Plant> = found.into_iter().map(|i| self.plants[i as usize]).filter(|p| p.high > 1.25 && p.r > 0.75 && far(p) < reach).collect();
        found.sort_by(|p, q| far(p).total_cmp(&far(q)));
        found
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn bare(plants: Vec<Plant>) -> (Green, Land) {
        let cells = 20;
        let mut grid = vec![Vec::new(); cells * cells];
        for (i, p) in plants.iter().enumerate() {
            for cz in ((p.z - p.r) / CELL) as usize..=((p.z + p.r) / CELL) as usize {
                for cx in ((p.x - p.r) / CELL) as usize..=((p.x + p.r) / CELL) as usize {
                    grid[cz * cells + cx].push(i as u32);
                }
            }
        }
        (Green { seed: 3, plants, grid, cells, roofed: vec![0; 401], across: 160 }, Land::flat(160.0))
    }

    #[test]
    fn a_bush_hides_who_crouches_in_it_and_he_sees_out() {
        let ground = Land::flat(160.0).height(80.0, 80.0);
        let (g, land) = bare(vec![Plant { x: 80.0, z: 80.0, y: ground, r: 1.2, high: 1.5 }]);
        let eye = [80.0, ground + 1.62, 50.0];
        let (crouched, head) = ([80.0, ground + 0.8, 80.0], [80.0, ground + 1.7, 80.0]);
        assert!(g.hides(&land, eye, crouched));
        assert!(!g.hides(&land, crouched, eye), "out of it he sees");
        assert!(!g.hides(&land, eye, head), "over it a head is seen");
        assert!(g.hides(&land, eye, [80.0, ground + 0.8, 90.0]), "and behind it");
        assert!(!g.hides(&land, eye, [84.0, ground + 1.3, 80.0]), "beside it nobody is hidden");
    }

    #[test]
    fn grass_hides_who_lies_in_it_from_far_and_not_from_near() {
        let (g, land) = bare(Vec::new());
        // A place where it is high.
        let (x, z) = (0..4000).map(|k| (40.0 + (k % 60) as f32, 70.0 + (k / 60) as f32)).max_by(|p, q| g.grass(&land, p.0, p.1).total_cmp(&g.grass(&land, q.0, q.1))).unwrap();
        let y = land.height(x, z);
        assert!(g.grass(&land, x, z) > 0.35, "{}", g.grass(&land, x, z));
        assert!(g.hides(&land, [x, y + 1.62, z - 45.0], [x, y + 0.15, z]));
        // Where it stands highest one finds him two steps away.
        assert!(!g.hides(&land, [x, y + 1.62, z - 2.0], [x, y + 0.15, z]));
        assert!(!g.hides(&land, [x, y + 1.62, z - 45.0], [x, y + 1.3, z]), "who stands is seen");
    }

    #[test]
    fn grass_on_a_rise_between_two_hides_as_well() {
        let (g, mut land) = bare(Vec::new());
        let (x, z) = (0..4000).map(|k| (40.0 + (k % 60) as f32, 70.0 + (k / 60) as f32)).max_by(|p, q| g.grass(&land, p.0, p.1).total_cmp(&g.grass(&land, q.0, q.1))).unwrap();
        let y = land.height(x, z);
        // Two who stand sixty metres apart, and halfway a rise as high as their chests.
        let (a, b) = ([x, y + 1.62, z - 30.0], [x, y + 1.62, z + 30.0]);
        assert!(!g.hides(&land, a, b));
        land.raise(x, z, 6.0, 1.3);
        assert!(g.hides(&land, a, b), "grass {}", g.grass(&land, x, z));
    }

    #[test]
    fn a_look_goes_through_where_no_leaves_are_drawn() {
        let land = Land::flat(160.0);
        let b = Block { lo: [79.0, 79.0], hi: [81.0, 81.0], y: [4.0, 8.0], solid: Solid::Leaves };
        let through = |x: f32, y: f32| meets_a_crown(&land, [x, y, 60.0], [0.0, 0.0, 1.0], &b, 19.0, 100.0).is_some();
        assert!(through(80.0, 6.0 - if crown_of(&land, &b) == 2 { -1.5 } else { 0.5 }));
        assert!(!through(80.95, 7.8), "beside its top there is sky");
    }

    #[test]
    fn nothing_grows_in_a_house() {
        let game = Battle::new(11, BattleConfig { size_m: 300.0, bots: 1, green: true, ..BattleConfig::default() });
        let green = game.green.clone().unwrap();
        for h in game.houses.iter() {
            let middle = ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
            assert_eq!(green.grass(&game.land, middle.0, middle.1), 0.0);
            assert!(green.near(middle.0, middle.1, 3.0).is_empty());
        }
    }

    #[test]
    fn who_is_hidden_from_a_bot_is_not_in_a_picture_from_there_either() {
        let mut game = Battle::new(11, BattleConfig { size_m: 300.0, bots: 1, green: true, real: true, ..BattleConfig::default() });
        let (mut agree, mut all, mut hidden) = (0, 0, 0);
        for k in 0..400u32 {
            let at = |s: u32| 40.0 + (hash2(9, k as i32, s as i32) % 2200) as f32 / 10.0;
            let (x, z) = (at(1), at(2));
            let way = at(3);
            let far = 8.0 + (k % 40) as f32;
            let (tx, tz) = (x + way.sin() * far, z + way.cos() * far);
            if game.land.height(x, z) < 0.6 || game.land.height(tx, tz) < 0.6 || !game.free(x, z) || !game.free(tx, tz) {
                continue;
            }
            game.set_down(x, z, way);
            let y = game.land.surface(tx, tz);
            let him = &mut game.fighters[1];
            (him.x, him.y, him.z, him.stance) = (tx, y, tz, (k % 3) as usize);
            let (eye, head, chest) = (game.player().eye(), game.fighters[1].eye(), game.fighters[1].chest());
            if game.blocked(eye, chest) || game.blocked(eye, head) {
                continue;
            }
            let green = game.green.clone().unwrap();
            let away = green.hides(&game.land, eye, chest) && green.hides(&game.land, eye, head);
            let points = super::super::view::View::of(&game).shown().iter().find(|s| s.0 == 1).map_or(0, |s| s.1);
            // Of the size he would have in the open.
            let whole = (super::super::view::focal() / far).powi(2) * [0.7, 0.45, 0.3][(k % 3) as usize];
            let seen = points as f32 / whole;
            all += 1;
            hidden += u32::from(away);
            agree += u32::from(if away { seen < 0.35 } else { seen > 0.08 });
        }
        assert!(all > 120 && hidden > 10, "{all} places, {hidden} hidden");
        assert!(agree * 100 >= all * 88, "{agree} of {all}, {hidden} hidden");
    }
}
