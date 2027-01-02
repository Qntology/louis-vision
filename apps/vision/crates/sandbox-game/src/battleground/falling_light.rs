//! How much light there is really at a place the camera on his chest looks at (bodycam.rs). The island paints a room as light as the yard before it, so that
//! whoever plays sees what lies there. A film has one exposure for both: set for a room, its windows and the open door burn out, and from the yard the
//! rooms are black. So every point of the picture gets, beside its paint, by how much it is lighter or darker than its paint says: through the openings of
//! the room he is in light falls onto the floor and the wall opposite, the sun throws its patch, and his own lamp lights the room a little from
//! where it strikes. Nothing of it is known to the rules, and no bot sees better or worse by it. How strong each of them is, is assumed.

use super::houses::side_of;
use super::world::Battle;

type V = [f32; 3];

/// Of its paint what a room has without any opening near by, and what is outside of it when one looks out.
const ROOM: f32 = 0.40;
const OUT: f32 = 5.5;
/// Rooms seen from outside by day.
const WITHIN: f32 = 0.38;
/// The sky through an opening, by its size and how far away it is; and the patch of the sun.
const SKY: f32 = 1.5;
const MOST: f32 = 2.1;
const SUN: f32 = 2.3;
/// What a lamp gives back from where it strikes, beside how dark it is there without it, and about its beam, and in the heart of that.
const BACK: f32 = 2.4;
const BESIDE: f32 = 1.2;
const HEART: f32 = 3.2;

/// A window or an open door of the room he is in.
struct Hole {
    mid: V,
    /// The way out through it.
    out: [f32; 2],
    half: f32,
    y: [f32; 2],
    /// The sun stands before it.
    sunny: bool,
}

pub(super) struct Falling<'a> {
    game: &'a Battle,
    /// The walls and the floor and ceiling of the room he is in, by day.
    room: Option<([f32; 2], [f32; 2], [f32; 2])>,
    holes: Vec<Hole>,
    sun: V,
    day: bool,
    /// Where his own lamp is, the way it shines, where it strikes and how much of it comes back.
    lamp: Option<(V, V, V, f32)>,
}

impl<'a> Falling<'a> {
    pub fn about(game: &'a Battle, eye: V, sun: V, overcast: bool) -> Self {
        let day = game.config.dark < 0.25 && (!game.in_works() || game.is_open()) && game.homes.is_some();
        let room = game.room_of(eye).filter(|_| day);
        let mut holes = Vec::new();
        if let Some((house, storey)) = room {
            let h = &game.houses[house];
            let shut = game.shut_sides(house as u32);
            for o in h.openings.iter().filter(|o| o.storey == storey && !o.is_well(h.floor)) {
                let b = o.pane.map(|p| game.blocks[p as usize]);
                let open = if o.window { b.is_some() } else { shut[side_of(o.out)] != [true; 2] };
                if !open {
                    continue;
                }
                let out = [o.out.sin().round(), o.out.cos().round()];
                let along = if out[0].abs() > 0.5 { 1 } else { 0 };
                let (half, y) = match b.filter(|_| o.window) {
                    Some(b) => ((b.hi[along] - b.lo[along]) / 2.0, b.y),
                    None => (0.55, [o.at[1] - 1.6, o.at[1] + 0.6]),
                };
                let before = [o.at[0] + out[0] * 0.6, (y[0] + y[1]) / 2.0, o.at[2] + out[1] * 0.6];
                let sunny = !overcast && sun[0] * out[0] + sun[2] * out[1] > 0.05 && game.first_solid(before, sun, 60.0) >= 60.0;
                holes.push(Hole { mid: [o.at[0], (y[0] + y[1]) / 2.0, o.at[2]], out, half, y, sunny });
            }
        }
        // A house without any window is dim already (lamp.rs).
        let room = room.filter(|_| !holes.is_empty()).map(|(house, _)| { let h = &game.houses[house]; (h.lo, h.hi, [h.floor - 0.4, h.floor + 40.0]) });
        let lamp = game.lamp_of(game.me).filter(|l| game.light_without_lamps(l.at) < 0.6).map(|l| {
            let far = game.first_block(l.at, l.way, 14.0);
            (l.at, l.way, [0, 1, 2].map(|k| l.at[k] + l.way[k] * (far - 0.1)), 1.0 / (1.0 + (far / 5.0).powi(2)))
        });
        Falling { game, room, holes, sun, day, lamp }
    }

    /// Whether it says anything but 1 anywhere.
    pub fn asks(&self) -> bool {
        self.day || self.lamp.is_some()
    }

    /// The same about his own hands: what his lamp gives back to them is counted where they are painted.
    pub fn at_his_hands(&self, p: V) -> f32 {
        if self.room.is_none() { 1.0 } else { ROOM + self.holes.iter().map(|h| h.gives(p, self.sun)).sum::<f32>().min(MOST) }
    }

    /// So many times as light it is at this place as its paint says.
    pub fn at(&self, p: V) -> f32 {
        let mut much = 1.0;
        // Over a cellar of a map the ground lies a hair below where its house ends: the yard over every bunker was shown as a room, nearly black.
        let lift = if self.game.raid.is_some() { 0.08 } else { 0.0 };
        if let Some((lo, hi, y)) = self.room {
            if p[0] < lo[0] - 0.05 || p[0] > hi[0] + 0.05 || p[2] < lo[1] - 0.05 || p[2] > hi[1] + 0.05 || p[1] < y[0] || p[1] > y[1] {
                return OUT;
            }
            much = ROOM + self.holes.iter().map(|h| h.gives(p, self.sun)).sum::<f32>().min(MOST + SUN);
        } else if self.day && self.game.homes.as_ref().is_some_and(|h| h.house_at([p[0], p[1] + lift, p[2]]).is_some()) {
            much = WITHIN;
        }
        if let Some((at, way, strikes, back)) = self.lamp {
            let off = (0..3).map(|k| (p[k] - strikes[k]).powi(2)).sum::<f32>();
            let to = [0, 1, 2].map(|k| p[k] - at[k]);
            let far = to.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.2);
            let faces = (0..3).map(|k| to[k] * way[k]).sum::<f32>() / far;
            much += BACK * back / (1.0 + off / 3.5) + (BESIDE * super::lamp::soft(0.55, 0.95, faces) + HEART * super::lamp::soft(0.958, 0.998, faces)) / (1.0 + (far / 6.0).powi(2));
        }
        much
    }
}

impl Hole {
    fn gives(&self, p: V, sun: V) -> f32 {
        let d = [p[0] - self.mid[0], p[1] - self.mid[1], p[2] - self.mid[2]];
        let deep = -(d[0] * self.out[0] + d[2] * self.out[1]);
        if deep < 0.0 {
            return 0.0;
        }
        let far = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let size = 2.0 * self.half * (self.y[1] - self.y[0]);
        let sky = SKY * size * (deep + 0.15) / (far * far + 0.8).powf(1.25);
        if !self.sunny {
            return sky;
        }
        let t = deep / (sun[0] * self.out[0] + sun[2] * self.out[1]).max(0.05);
        let aside = (d[0] + sun[0] * t) * self.out[1] - (d[2] + sun[2] * t) * self.out[0];
        let high = p[1] + sun[1] * t;
        // Its edge grows softer the farther it has fallen.
        let soft = 0.05 + 0.03 * t;
        let inside = (self.half - aside.abs()).min(high - self.y[0]).min(self.y[1] - high);
        sky + SUN * (inside / soft).clamp(0.0, 1.0)
    }
}
