//! Foundry as it is laid out: an old metal works under one roof (foundry.rs says what lies where, and has the tools). The plan comes first, as the bots and
//! the raid player were measured on it; then what it is made to look like, which moves nothing of the plan: things about its plain boxes (foundry_things.rs),
//! lamps, furniture in its rooms, and in places that are free a few more machines and loads.

use sandbox_world::rng::Rng;

use super::doors::HALF_SINGLE;
use super::foundry::{Hangs, TREAD};
use super::foundry_things::Metal;
use super::land::Land;
use super::outdoor_things::Out;
use super::station_things::Station;
use super::foundry::{amid, at, on, Area, Exit, Gap, Plan, Room, ABOVE, AT, BARRED, BOXES, GATE, GROUND, LONG, POST, PRESS, RACK, RUN, SIZE, STEEL, TABLE, TOP, UNDER};
use super::rooms::{Opening, Works, HIGH, SLAB, STOREY};
use super::wares::{Chest, Use, EAST_KEY, STRONG_KEY, WEST_KEY};
use super::world::Solid;

const OVEN: [f32; 3] = [128.0, 70.0, 48.0];
const BELT: [f32; 3] = [70.0, 72.0, 76.0];

/// The rooms of the north and the south row: from where to where. Between two of them nobody fits.
const NORTH: [[f32; 2]; 4] = [[0.4, 24.0], [24.6, 50.0], [50.6, 77.0], [77.6, 103.6]];
const SOUTH: [[f32; 2]; 4] = [[0.4, 22.0], [22.6, 50.0], [50.6, 80.0], [80.6, 103.6]];
const OFFICE: [[f32; 2]; 2] = [[10.0, 22.0], [22.0, 50.0]];
const PASSAGE: [[f32; 2]; 2] = [[30.9, 77.1], [34.0, 37.0]];

pub fn build(seed: u64) -> Plan {
    let mut dice = Rng::new(seed ^ 0x666f_756e_6472_79);
    let mut p = Plan { size: SIZE, bounds: [at(0.0, 0.0), at(LONG[0], LONG[1])], ..Plan::default() };
    let (whole, end) = (at(0.0, 0.0), at(LONG[0], LONG[1]));
    // Which room is what, and which of the two gates in the south is open.
    let mut uses = [Use::Stores, Use::Strongroom, Use::Workshop, Use::Canteen, Use::Lockers, Use::FirstAid, Use::Pumps];
    for i in (1..uses.len()).rev() {
        uses.swap(i, dice.below(i as u32 + 1) as usize);
    }
    let gate = if dice.below(2) == 0 { 0 } else { 3 };
    let mut uses = uses.into_iter();

    // The passage first: what lies lowest is asked for first where one house stands over another.
    let [px, pz] = PASSAGE;
    let (lo, hi) = (at(px[0], pz[0]), at(px[1], pz[1]));
    let mut home = p.walls(&Room { lo, hi, floor: UNDER, storeys: 1, works: Works::Dim, gaps: &[] });
    p.solid(lo, hi, [UNDER - 0.05, UNDER], Solid::Floor);
    let mid = (pz[0] + pz[1]) / 2.0;
    let wells = [(px[0] + 0.1, px[0] + 0.1 + RUN), (px[1] - 0.1 - RUN, px[1] - 0.1)];
    p.flight(at(wells[0].1, mid), 0, -1.0, 1.4, UNDER, None);
    p.flight(at(wells[1].0, mid), 0, 1.0, 1.4, UNDER, None);
    for (a, b) in wells {
        // One hears through them, and a little light falls down.
        let m = at((a + b) / 2.0, mid);
        home.openings.push(Opening { storey: 0, at: [m[0], UNDER + HIGH, m[1]], out: 0.0, window: true, pane: None });
    }
    // Its ceiling is the floor of the hall: only a beam of its own ends its blocks.
    p.solid(at(54.0, pz[0]), at(54.3, pz[1]), [UNDER + HIGH - 0.15, UNDER + HIGH], Solid::Roof);
    p.bare.push(p.houses.len());
    p.houses.push(home);
    p.rooms.push((Use::Passage, Area { lo, hi, y: UNDER }));

    // The two rows, and the rooms in the east.
    let mut rows = Vec::new();
    for x in NORTH {
        rows.push((x, [58.0, 71.6], 2, uses.next().expect("seven uses")));
    }
    for (n, x) in SOUTH.into_iter().enumerate() {
        rows.push((x, [0.4, 13.0], 0, if n == gate { Use::Gate } else { uses.next().expect("seven uses") }));
    }
    rows.push(([88.0, 103.6], [20.0, 35.0], 3, Use::Workshop));
    rows.push(([88.0, 103.6], [35.6, 51.0], 3, Use::Stores));
    let mut doors = Vec::new();
    // For what is hung on them later: the face of every room to the hall, and what is in it.
    let mut faces: Vec<Face> = Vec::new();
    // Where no furniture may be stood: the ways from a hole in a wall into its room, and the floor before a window without glass.
    let mut open: Vec<([f32; 2], [f32; 2], f32)> = Vec::new();
    // Rooms that stand side by side have a door from one into the other, two and two: none is a dead end.
    let between: Vec<f32> = (0..rows.len() / 2).map(|n| { let r = &rows[2 * n]; let run = if r.2 % 2 == 0 { r.1 } else { r.0 }; amid(dice.range_f32(run[0] + 3.0, run[1] - 3.0) + AT[1 - r.2 % 2]) }).collect();
    for (n, (x, z, side, what)) in rows.iter().enumerate() {
        let (k, run) = (side % 2, if side % 2 == 0 { x } else { z });
        let door = dice.range_f32(run[0] + 3.0, run[1] - 3.0) + AT[k];
        let works = if matches!(what, Use::Stores | Use::Strongroom | Use::Pumps | Use::Lockers) { Works::Dim } else { Works::Lit };
        // A window beside the door would be a second gap; it looks out where there is another side to the hall.
        let mut gaps = vec![(0, *side, Gap::Door(door))];
        if works == Works::Lit {
            let far = if door - AT[k] > (run[0] + run[1]) / 2.0 { run[0] + 2.6 } else { run[1] - 2.6 } + AT[k];
            gaps.push((0, *side, Gap::Hole(far - 1.4, far + 1.4, 1.0, 2.2)));
        }
        // The first of the two has the leaf, the second only the hole. On the side along which they stand.
        let (next, p_at) = (1 - side % 2, between[n / 2]);
        gaps.push(if n % 2 == 0 { (0, next, Gap::Door(p_at)) } else { (0, next + 2, Gap::Hole(p_at - HALF_SINGLE, p_at + HALF_SINGLE, 0.0, 2.2)) });
        let home = p.walls(&Room { lo: at(x[0], z[0]), hi: at(x[1], z[1]), floor: GROUND, storeys: 1, works, gaps: &gaps });
        p.roof(home);
        // Between rows of racks or pumps no furniture has room: somebody would be walled in behind it.
        if matches!(what, Use::Stores | Use::Strongroom | Use::Lockers | Use::Pumps) {
            p.bare.push(p.houses.len() - 1);
        }
        let front = if side % 2 == 0 { z } else { x }[usize::from(*side < 2)] + AT[1 - k];
        let holes = gaps.iter().filter(|g| g.1 == *side).map(|g| match g.2 { Gap::Door(m) => [m - 1.2, m + 1.2], Gap::Hole(a, b, ..) => [a - 0.2, b + 0.2], Gap::Window(m) => [m - 1.1, m + 1.1] }).collect();
        // The furniture keeps the ways of doors open by itself, but not that of the hole in the wall between two rooms, nor the view out of a window.
        let rect = [at(x[0], z[0]), at(x[1], z[1])];
        let side_to = if n % 2 == 0 { next } else { next + 2 };
        let (along, across) = (side_to % 2, 1 - side_to % 2);
        let (mut a, mut b) = ([0.0; 2], [0.0; 2]);
        (a[along], b[along]) = (p_at - 0.65, p_at + 0.65);
        let (wall, middle) = (rect[usize::from(side_to < 2)][across], (rect[0][across] + rect[1][across]) / 2.0);
        (a[across], b[across]) = (wall.min(middle), wall.max(middle));
        open.push((a, b, GROUND));
        // And on to the middle of the room, to which the furniture keeps the way from its door.
        let other = (rect[0][along] + rect[1][along]) / 2.0;
        (a[across], b[across]) = (middle - 0.65, middle + 0.65);
        (a[along], b[along]) = (p_at.min(other) - 0.65, p_at.max(other) + 0.65);
        open.push((a, b, GROUND));
        for g in gaps.iter().filter(|g| g.1 == *side) {
            if let Gap::Hole(from, to, ..) = g.2 {
                let wall = rect[usize::from(*side < 2)][1 - k];
                let inner = wall - if *side < 2 { 1.0 } else { -1.0 };
                let (mut a, mut b) = ([0.0; 2], [0.0; 2]);
                (a[k], b[k], a[1 - k], b[1 - k]) = (from, to, wall.min(inner), wall.max(inner));
                open.push((a, b, GROUND));
            }
        }
        faces.push(Face { k, at: front + if *side < 2 { 0.11 } else { -0.11 }, out: if *side < 2 { 1.0 } else { -1.0 }, run: [run[0] + AT[k] + 0.3, run[1] + AT[k] - 0.3], holes });
        if *what == Use::Strongroom {
            // Its own door and that to its neighbour.
            let middle = |k: usize, along: f32, side: f32| { let mut m = [side + AT[1 - k], GROUND, side + AT[1 - k]]; m[k * 2] = along; m };
            let run = |r: &([f32; 2], [f32; 2], usize, Use)| if side % 2 == 0 { r.0 } else { r.1 };
            let front = if side % 2 == 0 { z } else { x };
            p.locks.push((middle(side % 2, amid(door), if *side < 2 { front[1] } else { front[0] }), STRONG_KEY));
            p.locks.push((middle(1 - side % 2, p_at, run(&rows[n - n % 2])[1]), STRONG_KEY));
        }
        doors.push(door);
        p.rooms.push((*what, Area { lo: at(x[0], z[0]), hi: at(x[1], z[1]), y: GROUND }));
    }

    // The offices: a door to the corridor behind them and one to the south, stairs along the wall, and above windows without glass over the hall.
    let [ox, oz] = OFFICE;
    let west = at(0.0, oz[0] + dice.range_f32(4.0, 12.0))[1];
    let gaps = [
        (0, 3, Gap::Door(west)), (0, 2, Gap::Door(at(ox[1] - 3.0, 0.0)[0])), (0, 1, Gap::Window(at(0.0, 30.0)[1])), (1, 1, Gap::Door(at(0.0, 41.0)[1])),
        (1, 1, Gap::Hole(at(0.0, 25.0)[1], at(0.0, 29.0)[1], 1.0, 2.2)), (1, 1, Gap::Hole(at(0.0, 32.0)[1], at(0.0, 36.0)[1], 1.0, 2.2)), (1, 0, Gap::Window(at(18.0, 0.0)[0])), (1, 2, Gap::Window(at(16.0, 0.0)[0])),
    ];
    let mut home = p.walls(&Room { lo: at(ox[0], oz[0]), hi: at(ox[1], oz[1]), floor: GROUND, storeys: 2, works: Works::Lit, gaps: &gaps });
    let stairs = [ox[0] + 0.75, 40.0];
    p.flight(at(stairs[0], stairs[1]), 1, 1.0, 0.65, GROUND, None);
    p.slab(at(ox[0], oz[0]), at(ox[1], oz[1]), [ABOVE - SLAB, ABOVE], &[(at(stairs[0] - 0.65, stairs[1]), at(stairs[0] + 0.65, stairs[1] + RUN))]);
    home.stairs = Some((on(stairs[0], GROUND, stairs[1] - 0.6), on(stairs[0], ABOVE, stairs[1] + RUN + 0.6)));
    p.roof(home);
    p.rooms.push((Use::Office, Area { lo: at(ox[0], oz[0]), hi: at(ox[1], oz[1]), y: GROUND }));
    p.rooms.push((Use::Office, Area { lo: at(ox[0], oz[0]), hi: at(ox[1], oz[1]), y: ABOVE }));

    // The works about all of them, without a way out but the gate; the floor of the hall with the two wells in it.
    let home = p.walls(&Room { lo: whole, hi: end, floor: GROUND, storeys: 2, works: Works::Hall, gaps: &[] });
    p.slab(whole, end, [GROUND - SLAB, GROUND], &wells.map(|(a, b)| (at(a, mid - 1.4), at(b, mid + 1.4))));
    p.solid(whole, end, [TOP - SLAB, TOP], Solid::Roof);
    p.houses.push(home);
    p.rooms.push((Use::Hall, Area { lo: whole, hi: end, y: GROUND }));

    // From here on all is loose. First the way over the machines: out of the offices, across the hall, and down in the south-east.
    let (from, to) = (ox[1] + 0.1, 84.0);
    p.stands(at(from, 40.0), at(to, 42.0), [ABOVE - 0.08, ABOVE], Solid::Floor, STEEL);
    p.stands(at(82.0, 20.0), at(to, 40.0), [ABOVE - 0.08, ABOVE], Solid::Floor, STEEL);
    steel(&mut p, at(from, 42.0), at(to, 42.0), ABOVE);
    steel(&mut p, at(from, 40.0), at(82.0, 40.0), ABOVE);
    steel(&mut p, at(to, 20.0), at(to, 42.0), ABOVE);
    steel(&mut p, at(82.0, 20.0), at(82.0, 40.0), ABOVE);
    p.flight(at(83.0, 20.0 - RUN), 1, 1.0, 1.0, GROUND, Some(STEEL));
    for x in [32.0, 43.0, 54.0, 65.0, 76.0] {
        p.stands(at(x, 41.8), at(x + 0.2, 42.0), [GROUND, ABOVE - 0.08], Solid::Wall, STEEL);
    }
    for (n, (a, b)) in wells.into_iter().enumerate() {
        for z in [mid - 1.45, mid + 1.45] {
            steel(&mut p, at(a, z), at(b, z), GROUND);
        }
        let foot = if n == 0 { b + 0.05 } else { a - 0.05 };
        steel(&mut p, at(foot, mid - 1.45), at(foot, mid + 1.45), GROUND);
    }
    for (x, z) in [28.0, 44.0, 60.0, 76.0].into_iter().flat_map(|x| [20.0, 50.0].map(|z| (x, z))) {
        p.stands(at(x - 0.25, z - 0.25), at(x + 0.25, z + 0.25), [GROUND, TOP - SLAB], Solid::Wall, POST);
    }
    // Before a door nothing is left standing.
    let before: Vec<[f32; 2]> = rows.iter().zip(&doors).map(|((x, z, side, _), door)| match side { 0 => [door - AT[0], z[1] + 1.4], 2 => [door - AT[0], z[0] - 1.4], _ => [x[0] - 1.4, door - AT[1]] }).collect();
    // What lies between the walls of two rooms is closed beside their door.
    for (n, at_) in between.iter().enumerate() {
        let (a, b, k) = (&rows[2 * n], &rows[2 * n + 1], 1 - rows[2 * n].2 % 2);
        let run = |r: &([f32; 2], [f32; 2], usize, Use)| if k == 1 { r.0 } else { r.1 };
        // Across: from the wall of the one to that of the other.
        let across = [run(a)[1] + AT[1 - k] + 0.1, run(b)[0] + AT[1 - k] - 0.1];
        for (from, to, y) in [(at_ - 0.8, at_ - HALF_SINGLE, [0.0, HIGH]), (at_ + HALF_SINGLE, at_ + 0.8, [0.0, HIGH]), (at_ - HALF_SINGLE, at_ + HALF_SINGLE, [2.2, HIGH])] {
            let (mut lo, mut hi) = ([across[0]; 2], [across[1]; 2]);
            (lo[k], hi[k]) = (from, to);
            p.stands(lo, hi, y.map(|v| GROUND + v), Solid::Wall, POST);
        }
    }
    let mut plain = machines(&mut p, &mut dice, &before);
    for (n, (x, z, side, what)) in rows.iter().enumerate() {
        furnish(&mut p, &mut dice, (*x, *z), *side, doors[n] - AT[side % 2], *what, &mut plain);
    }
    offices(&mut p, &mut dice);
    // A crate stands in the way below, and something lies in the dark.
    let far = dice.range_f32(44.0, 64.0);
    p.chest(Chest::Crate, at(far, pz[1] - 0.1), 2, UNDER, Use::Passage);
    p.floors.extend([0.0, 1.0].map(|k| (on(40.0 + 24.0 * k + dice.range_f32(-3.0, 3.0), UNDER, pz[0] + 0.9), Use::Passage)));

    let gate = SOUTH[gate];
    let wide = (gate[0] + 6.0, gate[1] - 6.0);
    p.exits.push(Exit { area: Area { lo: at(wide.0, 0.6), hi: at(wide.1, 4.6), y: GROUND }, asks: None });
    // Two more want a key: behind the offices, and at the end of the corridor in the north-east.
    for (lo, hi, wall, asks) in [([0.2, 33.0], [3.6, 38.6], [0.1, 0.22], WEST_KEY), ([100.4, 52.4], [103.8, 56.6], [103.78, 103.9], EAST_KEY)] {
        p.exits.push(Exit { area: Area { lo: at(lo[0], lo[1]), hi: at(hi[0], hi[1]), y: GROUND }, asks: Some(asks) });
        p.stands(at(wall[0], lo[1] + 0.4), at(wall[1], hi[1] - 0.4), [GROUND, GROUND + 2.7], Solid::Wall, BARRED);
        let inner = if lo[0] < 1.0 { hi[0] } else { lo[0] };
        for (a, b) in [([inner - 0.1, lo[1]], [inner + 0.1, hi[1]]), ([lo[0], lo[1] - 0.1], [hi[0], lo[1] + 0.1]), ([lo[0], hi[1] - 0.1], [hi[0], hi[1] + 0.1])] {
            p.stands(at(a[0], a[1]), at(b[0], b[1]), [GROUND - 0.01, GROUND + 0.012], Solid::Floor, BARRED);
        }
    }
    p.stands(at(wide.0 + 1.0, 0.5), at(wide.1 - 1.0, 0.62), [GROUND, GROUND + 2.7], Solid::Wall, GATE);
    for (a, b) in [((wide.0, 4.5), (wide.1, 4.7)), ((wide.0 - 0.1, 0.62), (wide.0 + 0.1, 4.7)), ((wide.1 - 0.1, 0.62), (wide.1 + 0.1, 4.7))] {
        p.stands(at(a.0, a.1), at(b.0, b.1), [GROUND - 0.01, GROUND + 0.012], Solid::Floor, GATE);
    }

    // Behind the doors of the outer rooms and in the corridors at both ends.
    p.starts = vec![on(5.0, GROUND, 54.0), on(98.0, GROUND, 54.5), on(4.0, GROUND, 17.0), on(99.0, GROUND, 16.5), on(52.0, GROUND, 55.5)];
    let part = |lo: [f32; 2], hi: [f32; 2], y: f32| Area { lo: at(lo[0], lo[1]), hi: at(hi[0], hi[1]), y };
    p.parts = vec![part([24.0, 14.0], [54.0, 57.0], GROUND), part([56.0, 14.0], [87.0, 57.0], GROUND), part([10.0, 22.0], [22.0, 50.0], ABOVE), part([24.6, 52.0], [103.6, 71.6], GROUND)];
    // The plan is done. What it is made to look like has dice of its own: nothing of the plan moves for it.
    p.furnished = true;
    let mut dice_of_looks = Rng::new(seed ^ 0x776f_726b_73);
    let offices_doors = [[ox[0], west - AT[1]], [ox[1] - 3.0, oz[0]], [ox[1], 41.0]];
    let mut ways: Vec<[f32; 2]> = before.clone();
    ways.extend(offices_doors);
    ways.extend(between.iter().enumerate().map(|(n, m)| { let (a, k) = (&rows[2 * n], 1 - rows[2 * n].2 % 2); let mut d = [0.0; 2]; d[k] = m - AT[k]; d[1 - k] = if k == 1 { a.0[1] } else { a.1[1] }; d }));
    dresses(&mut p, &mut dice_of_looks, &plain);
    on_the_faces(&mut p, &mut dice_of_looks, &faces);
    under_the_roof(&mut p);
    loads(&mut p, &mut dice_of_looks, &ways);
    // Before the windows of the offices, on both floors.
    for (a, b, floor) in [(25.0, 29.0, ABOVE), (32.0, 36.0, ABOVE)] {
        open.push((at(ox[1] - 1.2, a), at(ox[1] - 0.1, b), floor));
    }
    mats(&mut p, &open);
    spills(&mut p, &mut dice_of_looks, &rows.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>());
    let oven = plain.iter().find_map(|one| if let Plain::Oven(m) = one { Some(*m) } else { None }).expect("an oven");
    lamps(&mut p, &mut dice_of_looks, &rows.iter().map(|r| (r.0, r.1, r.3)).collect::<Vec<_>>(), oven);
    if dice.below(2) == 0 {
        p.mirrors(0);
    }
    if dice.below(2) == 0 {
        p.mirrors(1);
    }
    p
}

/// Presses in a row, an oven as high as the catwalk, a belt that breaks off twice, racks, and boxes wherever they were left.
fn machines(p: &mut Plan, dice: &mut Rng, doors: &[[f32; 2]]) -> Vec<Plain> {
    let mut plain = Vec::new();
    let mut taken: Vec<([f32; 2], f32)> = vec![([32.0, 35.5], 4.0), ([75.5, 35.5], 4.0), ([83.0, 18.0], 4.5), ([52.0, 55.5], 2.0)];
    taken.extend(doors.iter().map(|d| (*d, 1.0)));
    for n in 0..5 {
        let (x, z) = (30.0 + 10.0 * n as f32 + dice.range_f32(-1.2, 1.2), 26.0 + dice.range_f32(-1.5, 1.5));
        let (wide, c) = (dice.range_f32(2.0, 2.8), PRESS[dice.below(3) as usize]);
        // A bed, two posts and a head: one sees through between them.
        p.puts(at(x, z), [wide, 2.4, 0.95], c);
        for side in [-1.0, 1.0] {
            p.puts(at(x + side * (wide / 2.0 - 0.2), z), [0.4, 1.6, 3.0], c);
        }
        let (lo, hi) = (at(x - wide / 2.0, z - 0.8), at(x + wide / 2.0, z + 0.8));
        p.stands(lo, hi, [GROUND + 2.1, GROUND + 3.2], Solid::Wall, c.map(|v| v * 0.86));
        plain.push(Plain::Press(at(x, z), wide));
        taken.push(([x, z], 2.6));
    }
    let (x, z) = (dice.range_f32(50.0, 60.0), dice.range_f32(47.0, 48.5));
    p.puts(at(x, z), [6.0, 5.0, 2.4], OVEN);
    p.puts(at(x, z + 0.6), [4.0, 3.2, 5.2], OVEN.map(|v| v * 0.8));
    plain.push(Plain::Oven(at(x, z)));
    taken.push(([x, z], 5.2));
    let z = dice.range_f32(30.5, 32.0);
    let shift = dice.range_f32(-2.0, 2.0);
    for (a, b) in [(37.0, 46.0), (48.0, 57.0), (59.0, 69.0)] {
        p.puts(at((a + b) / 2.0 + shift, z), [b - a, 1.0, 0.92], BELT);
        plain.push(Plain::Belt(at((a + b) / 2.0 + shift, z), b - a));
        taken.extend((0..5).map(|k| ([a + (b - a) * k as f32 / 4.0 + shift, z], 1.8)));
    }
    for a in [26.0, 66.0] {
        let (x, z) = (a + dice.range_f32(0.0, 5.0), dice.range_f32(51.6, 53.0));
        plain.push(Plain::Rack(p.blocks.len()));
        p.puts(at(x + 4.0, z), [8.0, 0.7, 2.3], RACK);
        taken.extend((0..5).map(|k| ([x + 2.0 * k as f32, z], 1.9)));
    }
    let spots = [[24.0, 15.0], [81.0, 57.0]];
    let mut n = 0;
    for _ in 0..400 {
        let (x, z) = (dice.range_f32(spots[0][0], spots[1][0]), dice.range_f32(spots[0][1], spots[1][1]));
        let size = [dice.range_f32(0.9, 2.2), dice.range_f32(0.9, 1.4), dice.range_f32(0.9, 1.6)];
        // Every fifth is one to be searched, and has to have room before it.
        let searched = n % 5 == 4;
        let half = if searched { 1.7 } else { size[0].hypot(size[1]) / 2.0 };
        // Never so near to another that somebody would stick between them.
        if searched && !(17.0..54.0).contains(&z) || taken.iter().any(|(o, r)| (o[0] - x).hypot(o[1] - z) < r + half + 0.9) || (x - 28.0).rem_euclid(16.0).min(16.0 - (x - 28.0).rem_euclid(16.0)) < 2.4 || (39.0..43.0).contains(&z) {
            continue;
        }
        n += 1;
        if searched {
            p.chest(Chest::Crate, at(x, z), 2 * dice.below(2) as usize, GROUND, Use::Hall);
        } else {
            plain.push(Plain::Crate(p.blocks.len()));
            p.puts(at(x, z), size, BOXES[dice.below(3) as usize]);
        }
        if n % 3 == 0 && !searched {
            p.floors.push((on(x, GROUND, z + size[1] / 2.0 + 0.6), Use::Hall));
        }
        taken.push(([x, z], half + 0.6));
        if n == 17 {
            break;
        }
    }
    plain
}

/// What stands in a room of the rows: along its back wall what is searched, in its middle racks, benches or tables, and something on the floor.
#[allow(clippy::too_many_arguments)]
fn furnish(p: &mut Plan, dice: &mut Rng, (x, z): ([f32; 2], [f32; 2]), side: usize, door: f32, what: Use, plain: &mut Vec<Plain>) {
    if what == Use::Gate {
        return;
    }
    // Along the wall with the door, and from the back wall towards it.
    let k = side % 2;
    let (run, depth) = if k == 0 { (x, z) } else { (z, x) };
    let (back, way) = if side < 2 { (depth[0], 1.0) } else { (depth[1], -1.0) };
    let place = |a: f32, d: f32| if k == 0 { at(a, back + way * d) } else { at(back + way * d, a) };
    let long = run[1] - run[0];
    let n = if long > 18.0 { 3 + dice.below(2) } else { 2 };
    for i in 0..n {
        let a = run[0] + long * (i as f32 + 0.5) / n as f32 + dice.range_f32(-1.2, 1.2);
        p.chest(what.furniture(), place(a, 0.1), side, GROUND, what);
    }
    let size = |a: f32, d: f32, h: f32| if k == 0 { [a, d, h] } else { [d, a, h] };
    let deep = depth[1] - depth[0];
    for (row, d) in [deep * 0.42, deep * 0.68].into_iter().enumerate() {
        // In two halves with a way between them, and never before the door.
        let split = dice.range_f32(run[0] + long * 0.35, run[1] - long * 0.35);
        for (a, b) in [(run[0] + 1.6, split - 0.9), (split + 0.9, run[1] - 1.6)] {
            if b - a < 1.2 || row == 1 && door > a - 1.0 && door < b + 1.0 && deep * 0.32 < 3.0 {
                continue;
            }
            let i = p.blocks.len();
            plain.push(match what {
                Use::Stores | Use::Strongroom | Use::Lockers => Plain::Rack(i),
                Use::Pumps => Plain::Pump(i),
                _ => Plain::Table(i, what),
            });
            match what {
                Use::Stores | Use::Strongroom | Use::Lockers => p.puts(place((a + b) / 2.0, d), size(b - a, 0.6, 2.1), RACK),
                Use::Pumps => p.puts(place((a + b) / 2.0, d), size(1.8, 1.4, 1.5), PRESS[row]),
                _ => p.puts(place((a + b) / 2.0, d), size((b - a).min(3.6), 0.9, 0.85), TABLE),
            }
        }
    }
    for _ in 0..1 + dice.below(2) {
        let a = place(dice.range_f32(run[0] + 1.0, run[1] - 1.0), deep * 0.55);
        p.floors.push(([a[0], GROUND, a[1]], what));
    }
}

/// Desks and cabinets on both floors of the offices.
fn offices(p: &mut Plan, dice: &mut Rng) {
    let [x, z] = OFFICE;
    for (floor, chests) in [(GROUND, [34.5, 45.5]), (ABOVE, [24.5, 30.5])] {
        for c in chests {
            let c = c + dice.range_f32(-0.8, 0.8);
            // Below against the wall to the hall, above against that to the corridor.
            if floor == GROUND { p.chest(Chest::Cabinet, at(x[1] - 0.1, c), 3, floor, Use::Office) } else { p.chest(Chest::Cabinet, at(x[0] + 0.1, c), 1, floor, Use::Office) }
        }
        for (dx, dz) in [(5.0, 27.0), (7.5, 33.0), (6.0, 46.5)] {
            let m = at(x[0] + dx + dice.range_f32(-0.6, 0.6), dz + dice.range_f32(-0.6, 0.6));
            p.stands([m[0] - 0.9, m[1] - 0.4], [m[0] + 0.9, m[1] + 0.4], [floor, floor + 0.78], Solid::Wall, TABLE);
        }
        p.floors.push((on(x[0] + 4.0, floor, 30.0 + dice.range_f32(-1.0, 1.0)), Use::Office));
    }
    p.chest(Chest::Cabinet, at(x[0] + 6.0, z[1] - 0.1), 2, ABOVE, Use::Office);
}


/// A plain box of the plan, or a machine of a few, that is to look like something. Where it is a single box: its number.
enum Plain {
    Press([f32; 2], f32),
    Oven([f32; 2]),
    Belt([f32; 2], f32),
    Rack(usize),
    Crate(usize),
    Pump(usize),
    Table(usize, Use),
}

/// The side of a room to the hall: along which axis, where its face is, which way that looks, from where to where, and the stretches its door and window take.
struct Face {
    k: usize,
    at: f32,
    out: f32,
    run: [f32; 2],
    holes: Vec<[f32; 2]>,
}

fn thing(p: &mut Plan, what: Out, at: [f32; 2], floor: f32, quarter: u32) {
    p.things.push(what.stands(at, Some(floor), quarter));
}

fn metal(p: &mut Plan, what: Metal, at: [f32; 2], floor: f32, quarter: u32) {
    thing(p, Out::Metal(what), at, floor, quarter);
}

/// A level railing of round steel from one place to another, along x or along z.
fn steel(p: &mut Plan, a: [f32; 2], b: [f32; 2], floor: f32) {
    let (long, quarter) = if (b[0] - a[0]).abs() > (b[1] - a[1]).abs() { ((b[0] - a[0]).abs(), if b[0] > a[0] { 0 } else { 2 }) } else { ((b[1] - a[1]).abs(), if b[1] > a[1] { 1 } else { 3 }) };
    metal(p, Metal::Rail { long }, a, floor, quarter);
}

/// Side plates and sloping railings of a flight whose lowest step begins at `foot`.
fn stair_steel(p: &mut Plan, foot: [f32; 2], axis: usize, way: f32, half: f32, floor: f32) {
    let quarter = match (axis, way > 0.0) { (0, true) => 0, (1, true) => 1, (0, false) => 2, _ => 3 };
    for side in [-1.0, 1.0] {
        let mut m = foot;
        m[1 - axis] += side * (half + 0.02);
        thing(p, Out::Station(Station::Stringer { long: RUN, rise: STOREY }), m, floor, quarter);
        m[1 - axis] -= side * 0.09;
        thing(p, Out::Station(Station::Rail { long: RUN - TREAD, rise: STOREY }), m, floor, quarter);
    }
}

/// Every plain box gets what makes it the thing it stands for.
fn dresses(p: &mut Plan, dice: &mut Rng, plain: &[Plain]) {
    // The middle and the size of a single box.
    let of = |p: &Plan, i: usize| { let b = p.blocks[i]; ([(b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0], [b.hi[0] - b.lo[0], b.hi[1] - b.lo[1], b.y[1] - b.y[0]]) };
    for one in plain {
        let seed = dice.below(1 << 20);
        match *one {
            Plain::Press(m, wide) => metal(p, Metal::Press { wide }, m, GROUND, 0),
            Plain::Oven(m) => {
                metal(p, Metal::Oven, m, GROUND, 0);
                for x in [-1.2, 1.2] {
                    metal(p, Metal::Flue { high: TOP - SLAB - (GROUND + 5.2) }, [m[0] + x, m[1] + 0.6], GROUND + 5.2, 0);
                }
            }
            Plain::Belt(m, long) => metal(p, Metal::Belt { long }, m, GROUND, 0),
            Plain::Rack(i) => {
                let (m, [w, d, high]) = of(p, i);
                let k = usize::from(d > w);
                let (long, deep) = ([w, d][k], [w, d][1 - k]);
                // What is left of the box is the wall in the middle of the rack, before which things lie.
                let b = &mut p.blocks[i];
                (b.lo[1 - k], b.hi[1 - k]) = (b.lo[1 - k] + 0.13, b.hi[1 - k] - 0.13);
                p.paint.insert(i as u32, [64.0, 62.0, 58.0]);
                metal(p, Metal::Rack { long, deep, high, seed }, m, GROUND, k as u32);
            }
            Plain::Crate(i) => {
                let (m, [w, d, high]) = of(p, i);
                let b = &mut p.blocks[i];
                (0..2).for_each(|k| (b.lo[k], b.hi[k]) = (b.lo[k] + 0.02, b.hi[k] - 0.02));
                b.y[1] -= 0.02;
                p.paint.insert(i as u32, [[104.0, 82.0, 56.0], [52.0, 60.0, 58.0], [60.0, 46.0, 38.0]][seed as usize % 3]);
                metal(p, Metal::Crate { wide: w, deep: d, high, seed }, m, GROUND, 0);
            }
            Plain::Pump(i) => {
                let (m, [w, d, _]) = of(p, i);
                metal(p, Metal::Pump { seed }, m, GROUND, u32::from(d > w));
            }
            Plain::Table(i, what) => {
                let (m, [w, d, _]) = of(p, i);
                let (k, long) = (usize::from(d > w), w.max(d));
                let on = match what { Use::Workshop => Metal::Bench { long, seed }, Use::FirstAid => Metal::Couch { long }, _ => Metal::Mess { long, seed } };
                metal(p, on, m, GROUND, k as u32);
            }
        }
    }
}

/// On the faces of the rooms to the hall, where no door or window is: switch cabinets, extinguishers, boards, clocks, trays of cables.
fn on_the_faces(p: &mut Plan, dice: &mut Rng, faces: &[Face]) {
    for f in faces {
        // Which way the thing's own z looks, and with it its x.
        let quarter: u32 = match (f.k, f.out > 0.0) { (0, true) => 0, (1, false) => 1, (0, false) => 2, _ => 3 };
        let along = if quarter < 2 { 1.0 } else { -1.0 };
        let place = |u: f32| { let mut m = [0.0; 2]; (m[f.k], m[1 - f.k]) = (u, f.at); m };
        let mut u = f.run[0] + dice.range_f32(0.0, 1.5);
        while u + 1.2 < f.run[1] {
            if f.holes.iter().any(|h| h[0] < u + 1.2 && h[1] > u - 0.2) {
                u += 0.6;
                continue;
            }
            let from = if along > 0.0 { u } else { u + 1.0 };
            let seed = dice.below(1 << 20);
            match dice.below(4) {
                0 | 1 => metal(p, Metal::Cabinet { seed }, place(from), GROUND, quarter),
                2 => {
                    thing(p, Out::Station(Station::Extinguisher), place(u + 0.5), GROUND + 0.4, quarter);
                    thing(p, Out::Station(Station::Clock { seed }), place(u + 0.5), GROUND + 2.35, quarter);
                }
                _ => thing(p, Out::Station(Station::Notice { seed }), place(from), GROUND + 1.25, quarter),
            }
            u += dice.range_f32(2.4, 4.5);
        }
        let mut u = f.run[0];
        while u + 4.0 < f.run[1] {
            metal(p, Metal::Tray { long: 4.0 }, place(u + 2.0), GROUND + 2.55, quarter);
            u += 4.0;
        }
    }
}

/// What is high up and about the ways in the air: the crane, ducts and pipes, strips of dirty glass in the roof, rivets on the columns, gratings and stairs.
fn under_the_roof(p: &mut Plan) {
    for (x, z) in [28.0, 44.0, 60.0, 76.0].into_iter().flat_map(|x| [20.0, 50.0].map(|z| (x, z))) {
        metal(p, Metal::Column { high: TOP - SLAB - GROUND }, at(x, z), GROUND, 0);
    }
    // The crane runs on two beams over the roofs of the rooms; its hook hangs low over the floor.
    for z in [13.3, 57.5] {
        p.stands(at(23.0, z), at(87.0, z + 0.25), [GROUND + 4.9, GROUND + 5.1], Solid::Wall, [92.0, 84.0, 72.0]);
        for x in [24.0, 40.0, 56.0, 72.0, 86.0] {
            p.stands(at(x, z), at(x + 0.2, z + 0.25), [GROUND + 5.1, TOP - SLAB], Solid::Wall, [92.0, 84.0, 72.0]);
        }
    }
    metal(p, Metal::Crane { span: 44.4, drop: 1.7 }, at(46.0, 35.6), GROUND + 5.15, 1);
    for i in 0..6 {
        let x = 29.0 + 10.5 * i as f32;
        for z in [16.5, 54.5] {
            metal(p, Metal::Duct { long: 10.5 }, at(x, z), GROUND + 5.65, 0);
        }
        metal(p, Metal::Pipes { long: 10.5 }, at(x, 33.5), GROUND + 5.75, 0);
        for (n, z) in [23.5, 38.0, 47.0].into_iter().enumerate() {
            metal(p, Metal::Skylight { long: 8.5, wide: 2.4, seed: (i * 3 + n) as u32 }, at(x, z), TOP - SLAB - 0.04, 0);
        }
    }
    // The gratings of the catwalk, in lengths, and its steps.
    for i in 0..10 {
        let x = 22.1 + 6.19 * i as f32;
        metal(p, Metal::Grating { long: 6.19, wide: 2.0 }, at(x + 3.1, 41.0), ABOVE, 0);
    }
    for i in 0..4 {
        metal(p, Metal::Grating { long: 5.0, wide: 2.0 }, at(83.0, 22.5 + 5.0 * i as f32), ABOVE, 1);
    }
    stair_steel(p, at(83.0, 20.0 - RUN), 1, 1.0, 1.0, GROUND);
    let [px, pz] = PASSAGE;
    let mid = (pz[0] + pz[1]) / 2.0;
    stair_steel(p, at(px[0] + 0.1 + RUN, mid), 0, -1.0, 1.4, UNDER);
    stair_steel(p, at(px[1] - 0.1 - RUN, mid), 0, 1.0, 1.4, UNDER);
    // Pipes and a tray along the passage.
    for i in 0..5 {
        let x = 38.0 + 7.2 * i as f32;
        metal(p, Metal::Pipes { long: 7.2 }, at(x, pz[1] - 0.5), UNDER + 2.1, 0);
        metal(p, Metal::Tray { long: 7.2 }, at(x, pz[0] + 0.11), UNDER + 2.2, 0);
    }
}

/// Machines and loads that stand where the plan left the floor of the hall free, far from every door and from all that somebody goes to.
fn loads(p: &mut Plan, dice: &mut Rng, doors: &[[f32; 2]]) {
    let land = Land::paved(SIZE);
    // What must stay free, by the middle in the works and how far about it.
    let mut free: Vec<([f32; 2], f32)> = doors.iter().map(|d| (at(d[0], d[1]), 3.0)).collect();
    free.extend(p.chests.iter().map(|c| ([c.before[0], c.before[2]], 1.2)));
    free.extend(p.floors.iter().map(|f| ([f.0[0], f.0[2]], 0.8)));
    free.extend(p.starts.iter().map(|s| ([s[0], s[2]], 2.5)));
    free.extend(p.exits.iter().map(|e| (e.area.middle()).map(|v| v)).map(|m| ([m[0], m[2]], 4.5)));
    for (x, z) in [(32.0, 35.5), (36.0, 35.5), (72.0, 35.5), (76.0, 35.5), (83.0, 16.0), (83.0, 19.0), (52.0, 55.5)] {
        free.push((at(x, z), 2.6));
    }
    let mut stands: Vec<([f32; 2], [f32; 2])> = p.blocks.iter().filter(|b| b.y[0] < GROUND + 1.9 && b.y[1] > GROUND + 0.15 && b.hi[0] - b.lo[0] < 20.0 && b.hi[1] - b.lo[1] < 20.0).map(|b| (b.lo, b.hi)).collect();
    let mut wanted: Vec<Out> = Vec::new();
    for _ in 0..5 {
        wanted.push(Out::Metal(Metal::Lathe { seed: dice.below(1 << 20) }));
        wanted.push(Out::Metal(Metal::ToolChest { seed: dice.below(1 << 20) }));
        wanted.push(Out::Metal(Metal::Moulds { seed: dice.below(1 << 20) }));
    }
    wanted.extend((0..4).map(|_| Out::Metal(Metal::Drill)));
    for _ in 0..3 {
        wanted.push(Out::Station(Station::Cartons { seed: dice.below(1 << 20) }));
        wanted.push(Out::Station(Station::Bottles { many: 3, seed: dice.below(1 << 20) }));
        wanted.push(Out::Pallets { n: 2 + dice.below(5), seed: dice.below(1 << 20) });
    }
    wanted.extend([Out::CableDrum { seed: 1 }, Out::CableDrum { seed: 6 }, Out::Beams { seed: dice.below(99) }, Out::Skip { c: [96.0, 82.0, 60.0], seed: dice.below(99) }, Out::ForkLift { c: [190.0, 148.0, 40.0], seed: dice.below(99) }]);
    wanted.extend((0..14).map(|_| Out::Barrel { c: [[52.0, 96.0, 140.0], [150.0, 60.0, 46.0], [86.0, 104.0, 80.0], [120.0, 96.0, 60.0]][dice.below(4) as usize] }));
    // The large ones first: they find room with more trouble.
    wanted.sort_by_key(|w| !matches!(w, Out::ForkLift { .. } | Out::Skip { .. } | Out::Beams { .. }));
    for (n, what) in wanted.into_iter().enumerate() {
        for _ in 0..80 {
            // Most stand along the rooms, as things do that are put out of the way.
            let z = match n % 5 { 0 | 1 => dice.range_f32(14.3, 17.5), 2 | 3 => dice.range_f32(52.5, 56.8), _ => dice.range_f32(18.0, 52.0) };
            let spot = at(dice.range_f32(23.5, 86.0), z);
            let standing = what.clone().stands(spot, Some(GROUND), dice.below(4));
            let hulls: Vec<([f32; 2], [f32; 2])> = standing.hull(&land).into_iter().map(|h| (h.0.lo, h.0.hi)).collect();
            let Some(lo) = hulls.iter().map(|h| h.0).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1])]) else { break };
            let hi = hulls.iter().map(|h| h.1).fold(lo, |a, b| [a[0].max(b[0]), a[1].max(b[1])]);
            // A way of more than a metre stays open all about it.
            let clear = !stands.iter().any(|(a, b)| a[0] < hi[0] + 1.3 && b[0] > lo[0] - 1.3 && a[1] < hi[1] + 1.3 && b[1] > lo[1] - 1.3)
                && !free.iter().any(|(m, r)| m[0] > lo[0] - r && m[0] < hi[0] + r && m[1] > lo[1] - r && m[1] < hi[1] + r);
            if clear {
                stands.push((lo, hi));
                p.things.push(standing);
                break;
            }
        }
    }
}

/// Runners of rubber on which no furniture is stood: where `open` says, and from before everything that is searched in a room to the middle of that room, to
/// which the furniture keeps a way from every door by itself. So nothing is walled in.
fn mats(p: &mut Plan, open: &[([f32; 2], [f32; 2], f32)]) {
    let mut all = open.to_vec();
    // Upstairs the floor is of boards: what lies on it there is no concrete to the ear.
    for c in p.chests.iter().filter(|c| c.room != Use::Hall && c.room != Use::Passage) {
        let [x, y, z] = c.before;
        let Some(room) = p.rooms.iter().find(|r| r.0 == c.room && (r.1.y - y).abs() < 0.3 && r.1.holds(c.before)) else { continue };
        let m = room.1.middle();
        // First straight out from its front to the middle line of the room, then along that line.
        let k = if (c.before[0] - c.at[0]).abs() > (c.before[2] - c.at[2]).abs() { 0 } else { 1 };
        let mut corner = [x, z];
        corner[k] = [m[0], m[2]][k];
        for (a, b) in [([x, z], corner), (corner, [m[0], m[2]])] {
            all.push(([a[0].min(b[0]) - 0.45, a[1].min(b[1]) - 0.45], [a[0].max(b[0]) + 0.45, a[1].max(b[1]) + 0.45], y));
        }
    }
    // Seen, they are walkways: concrete between two yellow lines.
    for (a, b, floor) in all {
        p.stands(a, b, [floor, floor + 0.062], Solid::Floor, if floor > GROUND + 0.1 { [112.0, 100.0, 84.0] } else { super::maps::CONCRETE });
        let k = usize::from(b[1] - a[1] > b[0] - a[0]);
        for side in [a[1 - k], b[1 - k] - 0.07] {
            let (mut c, mut e) = (a, b);
            (c[1 - k], e[1 - k]) = (side, side + 0.07);
            p.stands(c, e, [floor, floor + 0.066], Solid::Floor, [192.0, 158.0, 42.0]);
        }
    }
}

/// What is spilled and left about: oil, swarf and scrap, sand, hoses and gloves, papers and glass; and on the roofs of the rooms what was put up there.
fn spills(p: &mut Plan, dice: &mut Rng, rooms: &[([f32; 2], [f32; 2])]) {
    for i in 0..120 {
        let m = at(dice.range_f32(23.0, 86.5), dice.range_f32(14.0, 57.0));
        let seed = dice.below(1 << 20);
        let quarter = dice.below(4);
        match i % 10 {
            0..=2 => metal(p, Metal::Stain { r: dice.range_f32(0.25, 0.75), seed }, m, GROUND, quarter),
            3 | 4 => metal(p, Metal::Scrap { seed }, m, GROUND, quarter),
            5 => metal(p, Metal::Hose { seed }, m, GROUND, quarter),
            6 if i % 30 == 6 => metal(p, Metal::Sand { seed }, m, GROUND, quarter),
            6 | 7 => thing(p, Out::Station(Station::BrokenGlass { seed }), m, GROUND, quarter),
            _ => thing(p, Out::Station(Station::Litter { seed }), m, GROUND, quarter),
        }
    }
    for (x, z) in rooms {
        // Papers on the floor of each room.
        for _ in 0..4 {
            let m = at(dice.range_f32(x[0] + 1.0, x[1] - 1.0), dice.range_f32(z[0] + 1.0, z[1] - 1.0));
            thing(p, Out::Station(Station::Litter { seed: dice.below(1 << 20) }), m, GROUND, dice.below(4));
        }
        // On its roof, seen from the catwalk: crates, a duct, scrap.
        for i in 0..3 {
            let m = at(x[0] + (x[1] - x[0]) * (i as f32 + 0.5) / 3.0 + dice.range_f32(-1.5, 1.5), dice.range_f32(z[0] + 2.0, z[1] - 2.0));
            let seed = dice.below(1 << 20);
            match dice.below(3) {
                0 => metal(p, Metal::Crate { wide: 1.6, deep: 1.1, high: dice.range_f32(0.6, 1.2), seed }, m, ABOVE, dice.below(2)),
                1 => metal(p, Metal::Duct { long: 4.0 }, m, ABOVE + 0.05, dice.below(2)),
                _ => metal(p, Metal::Moulds { seed }, m, ABOVE, dice.below(4)),
            }
        }
    }
}

/// Where the lamps of the hall hang, in the works: pools about the floor, clear of the catwalk. In the middle, about the start in the north aisle and over
/// the passage, it stays dusk: none of them is nearer to those than its light carries.
const HALL_LAMPS: [(f32, f32); 17] = [(27.0, 17.0), (39.0, 20.0), (51.0, 22.5), (63.0, 20.0), (75.0, 17.0), (27.0, 31.0), (39.0, 32.0), (66.0, 31.0), (77.0, 31.0), (27.0, 49.0), (40.0, 46.0), (65.0, 45.5), (77.0, 49.0), (37.0, 55.5), (66.0, 55.5), (86.0, 22.0), (86.0, 49.0)];

/// The lamps: bright pools over the hall under long shades of enamel and dusk between them, a glow at the doors of the oven, pale patches under the strips of
/// glass in the roof, rooms warm or cold by what hangs there and one of four dead, and two far apart in the passage.
fn lamps(p: &mut Plan, dice: &mut Rng, rooms: &[([f32; 2], [f32; 2], Use)], oven: [f32; 2]) {
    let hang = |p: &mut Plan, m: [f32; 2], y: f32, tube: bool, along_x: bool, burns: bool| p.lamps.push(Hangs { at: [m[0], y, m[1]], tube, along_x, burns });
    for (n, (x, z)) in HALL_LAMPS.into_iter().enumerate() {
        let m = at(x, z);
        // Two tubes in one shade; here and there one fitting is dead.
        let burns = n % 7 != 3;
        for d in [-0.06, 0.06] {
            hang(p, [m[0], m[1] + d], GROUND + 4.4, true, true, burns);
        }
        metal(p, Metal::Shade { rod: TOP - SLAB - GROUND - 4.4 }, m, GROUND + 4.4, 0);
    }
    // One weak bulb in the middle of it all, that the machines there are told apart.
    let m = at(52.0, 45.5);
    hang(p, m, GROUND + 4.4, false, true, true);
    metal(p, Metal::Shade { rod: TOP - SLAB - GROUND - 4.4 }, m, GROUND + 4.4, 0);
    // Within the brick of the oven, behind its doors, where nobody sees the lamp: the fire lights the floor before it.
    for x in [-0.8, 0.8] {
        hang(p, [oven[0] + x, oven[1] + 2.35], GROUND + 1.25, false, true, true);
    }
    // Over the roof, out of sight: what of the day comes through the dirty glass.
    for (x, z) in [(33.0, 23.5), (55.0, 23.5), (78.0, 23.5), (44.0, 47.0), (68.0, 47.0)] {
        hang(p, at(x, z), TOP - 0.1, true, true, true);
    }
    let mut room = 0;
    for (x, z, what) in rooms {
        let along_x = x[1] - x[0] >= z[1] - z[0];
        let (long, k) = if along_x { (x[1] - x[0], 0) } else { (z[1] - z[0], 1) };
        let n = (long / 8.0).round().max(1.0) as usize;
        // One of four is dead, but never that with the way out.
        room += 1;
        let burns = *what == Use::Gate || room % 4 != 0;
        // Warm bulbs or cold tubes, by what somebody screwed in.
        let tube = dice.below(2) == 0;
        for i in 0..n {
            let mut m = [(x[0] + x[1]) / 2.0, (z[0] + z[1]) / 2.0];
            m[k] = [x, z][k][0] + long * (i as f32 + 0.5) / n as f32;
            let m = at(m[0], m[1]);
            hang(p, m, GROUND + HIGH - 0.1, tube, along_x, burns);
            hang(p, [m[0] + 0.05, m[1]], GROUND + HIGH - 0.1, false, along_x, burns && !tube);
        }
    }
    for (z, y) in [(28.0, GROUND), (44.0, GROUND), (27.0, ABOVE), (45.0, ABOVE)] {
        hang(p, at(16.0, z), y + HIGH - 0.1, true, false, true);
        hang(p, at(16.0, z + 0.05), y + HIGH - 0.1, false, false, true);
    }
    for x in [36.0, 72.5] {
        hang(p, at(x, 35.5), UNDER + HIGH - 0.12, false, true, true);
    }
}

#[cfg(test)]
mod tests {
    use super::super::maps::Map;
    use super::super::{Battle, BattleConfig};
    use super::*;

    #[test]
    fn whatever_the_seed_what_was_added_leaves_every_place_to_be_come_to() {
        for seed in 0..24 {
            let b = Battle::new(seed, BattleConfig::raid_on(Map::Foundry, 0.0));
            assert_eq!(b.cut_off(), Vec::<String>::new(), "seed {seed}");
        }
    }

    #[test]
    fn strong_lamps_make_pools_in_the_hall_and_burning_ones_stay_out_of_the_passage_but_for_two() {
        for seed in 0..8 {
            let plan = build(seed);
            let high: Vec<&Hangs> = plan.lamps.iter().filter(|l| l.at[1] > GROUND + 4.0 && l.at[1] < GROUND + 5.0 && l.burns).collect();
            let below = plan.lamps.iter().filter(|l| l.at[1] < GROUND && l.burns).count();
            assert!(high.len() >= 28 && below == 2, "seed {seed}: {} {below}", high.len());
        }
    }

    #[test]
    fn probe_views() {
        let Ok(dir) = std::env::var("VIEWS") else { return };
        let seed = std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let mut b = Battle::new(seed, BattleConfig::raid_on(Map::Foundry, 0.0));
        b.third = false;
        let plan = b.raid.as_ref().unwrap().stage.plan.clone();
        let turned = (plan.gate().middle()[2] > 64.0, plan.parts[2].middle()[0] > 64.0);
        let place = |x: f32, z: f32| [if turned.1 { 116.0 - x } else { 12.0 + x }, if turned.0 { 100.0 - z } else { 28.0 + z }];
        let views: [(&str, [f32; 2], f32, [f32; 2], f32); 12] = [
            ("press", [34.0, 19.0], GROUND, [40.0, 27.0], 0.1), ("presses", [24.0, 24.0], GROUND, [60.0, 27.0], 0.05),
            ("oven", [50.0, 55.0], GROUND, [56.0, 47.0], 0.15), ("belt", [36.0, 35.0], GROUND, [55.0, 31.0], -0.15),
            ("crane", [36.0, 23.0], GROUND, [47.0, 36.0], 0.4), ("catwalk", [25.0, 41.0], ABOVE, [60.0, 38.0], -0.2),
            ("catwalk2", [83.0, 38.0], ABOVE, [55.0, 20.0], -0.25), ("stairs", [78.0, 16.0], GROUND, [84.0, 20.0], 0.2),
            ("column", [41.0, 17.0], GROUND, [44.0, 20.0], 0.2), ("southaisle", [24.0, 16.0], GROUND, [60.0, 15.0], 0.0),
            ("passage", [40.0, 35.5], UNDER, [60.0, 35.5], 0.0), ("highwide", [17.0, 25.0], ABOVE, [55.0, 40.0], -0.2),
        ];
        for (name, from, floor, to, pitch) in views {
            let (a, c) = (place(from[0], from[1]), place(to[0], to[1]));
            let f = &mut b.fighters[0];
            (f.x, f.y, f.z, f.yaw, f.pitch) = (a[0], floor, a[1], (c[0] - a[0]).atan2(c[1] - a[1]), pitch);
            f.kit.lamp_on = name == "passage";
            let frame = b.frame();
            std::fs::write(format!("{dir}/{name}.ppm"), [format!("P6 {} {} 255\n", frame.width, frame.height).into_bytes(), frame.rgb].concat()).unwrap();
        }
    }
}
