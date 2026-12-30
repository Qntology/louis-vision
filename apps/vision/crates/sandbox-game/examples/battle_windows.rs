//! Windows, doors, the way down from the plane and how somebody moves, to look at, as PPM: `battle_windows SEED FOLDER [NAME]` writes houses, panes and
//! doors, only those whose name begins with NAME if one is given; `battle_windows SEED FOLDER flight`; `battle_windows SEED FOLDER moves A|B|S|C|L1|L2|L3
//! [armed]` the steps of a vault or a landing from three sides.

use sandbox_game::battleground::rooms::Opening;
use sandbox_game::battleground::world::{Block, Solid};
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};

struct Studio {
    game: Battle,
    folder: String,
    only: String,
}

impl Studio {
    /// The player looks from `eye` to `to`, both in the world.
    fn takes(&mut self, name: &str, eye: [f32; 3], to: [f32; 3]) {
        if !name.starts_with(&self.only) {
            return;
        }
        let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
        let was = self.game.fighters.clone();
        let me = &mut self.game.fighters[0];
        (me.x, me.y, me.z, me.yaw, me.pitch) = (eye[0], eye[1] - 1.62, eye[2], d[0].atan2(d[2]), (d[1] / d[0].hypot(d[2])).atan());
        self.game.third = false;
        let f = self.game.clear_frame();
        std::fs::write(format!("{}/{name}.ppm", self.folder), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb].concat()).expect("the folder is there");
        self.game.fighters = was;
    }
}

/// A place beside an opening: so far out of it, and so far along the wall.
fn beside(o: &Opening, out: f32, along: f32, up: f32) -> [f32; 3] {
    let (s, c) = o.out.sin_cos();
    [o.at[0] + s * out + c * along, o.at[1] + up, o.at[2] + c * out - s * along]
}

/// Somebody gets over a thing in a gym, seen aslant from before it, from the side where the wall is left out, and as he sees himself: every second
/// step. A: a window at a stand; B: a low wall at a run; S: a lower one; C: out of an upper window; L: landings from a storey, in a roll and hard.
fn moves(seed: u64, folder: &str, what: &str, armed: bool) {
    let mut b = Battle::new(seed, BattleConfig { bots: 1, size_m: 800.0, ..BattleConfig::official_close() });
    let (x, z, up) = (400.0f32, 404.0f32, if what == "C" { 3.25 } else { 0.0 });
    let block = |lo: [f32; 3], hi: [f32; 3], solid: Solid| Block { lo: [x + lo[0], z + lo[2]], hi: [x + hi[0], z + hi[2]], y: [1.0 + up + lo[1], 1.0 + up + hi[1]], solid };
    let wall = |high: f32| block([-2.0, -4.0, 0.0], [2.0, high, 0.2], Solid::Wall);
    b.sets_up(match what {
        "A" | "C" => vec![wall(1.0), block([-2.0, 2.2, 0.0], [2.0, 3.0, 0.2], Solid::Wall), block([-2.0, 1.0, 0.0], [-0.9, 2.2, 0.2], Solid::Wall), block([-0.9, 1.0, 0.08], [0.9, 2.2, 0.12], Solid::Glass), block([-2.0, -0.25, -4.0], [2.0, 0.0, 0.0], Solid::Floor)],
        "B" => vec![wall(0.65)],
        "S" => vec![wall(0.42)],
        _ => vec![],
    });
    let me = &mut b.fighters[0];
    let runs = matches!(what, "B" | "S");
    let high = match what { "C" => 3.25, "L1" => 3.4, "L2" => 5.4, "L3" => 8.6, _ => 0.0 };
    (me.x, me.y, me.z, me.yaw, me.pitch, me.armed, me.mag, me.health) = (x, 1.0 + high, z + if runs { -5.0 } else if what.starts_with('L') { 0.0 } else { -0.85 }, 0.0, 0.0, armed, 30, 100.0);
    let press = |b: &mut Battle, keys: &[&str], n: u32| { b.act_unseen(&[StepInput::hold(keys, n)]).expect("a lawful act"); };
    if runs { press(&mut b, &["w", "LeftShift"], 21) } else { press(&mut b, &[], 2) }
    let falls = what.starts_with('L');
    if !falls { press(&mut b, &["w", "Space"], 1) }
    let steps = match what { "A" => 40, "B" | "S" => 26, "C" => 78, "L1" => 46, "L2" => 58, _ => 84 };
    // For a moving picture every step is drawn: `EVERY=1`.
    let every = std::env::var("EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
    for k in 0..steps {
        if k % every == 0 {
            let near = b.player().clone();
            let to = if what == "A" { [x, 2.0, z + 0.1] } else if runs { [x, 1.8, z + 0.1] } else { [near.x, near.y + 0.9, near.z + 0.2] };
            let far = if what == "C" || falls { 1.35 } else { 1.0 };
            for (name, eye) in [("a", [to[0] + 2.0 * far, to[1] + 0.5, to[2] + 2.2 * far]), ("b", [to[0] + 2.9 * far, to[1], to[2]])] {
                let mut s = b.clone();
                s.fighters[1] = near.clone();
                let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
                let cam = &mut s.fighters[0];
                (cam.x, cam.y, cam.z, cam.yaw, cam.pitch) = (eye[0], eye[1] - 1.62, eye[2], d[0].atan2(d[2]), (d[1] / d[0].hypot(d[2])).atan());
                s.third = false;
                s.lets_go(0);
                save(&s, folder, &format!("{what}_{name}_{k:02}"));
            }
            save(&b, folder, &format!("{what}_c_{k:02}"));
        }
        press(&mut b, if runs || what == "L2" { &["w", "LeftShift"] } else { &[] }, 1);
    }
}

fn save(b: &Battle, folder: &str, name: &str) {
    let f = b.clear_frame();
    std::fs::write(format!("{folder}/{name}.ppm"), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb].concat()).expect("the folder is there");
}

/// From the plane to the ground as the player sees it.
fn flight(seed: u64, folder: &str) {
    let mut b = Battle::new(seed, BattleConfig { bots: 1, ..BattleConfig::official_close() });
    let shot = |b: &Battle, name: &str| { let f = b.clear_frame(); std::fs::write(format!("{folder}/{name}.ppm"), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb].concat()).expect("the folder is there") };
    let look = |keys: &[&str], dx: i32, dy: i32, n: u32| StepInput { dx, dy, ..StepInput::hold(&[keys, &["LeftAlt"]].concat(), n) };
    let act = |b: &mut Battle, a: &[StepInput]| { b.act_unseen(a).expect("a lawful act"); };
    act(&mut b, &[StepInput::wait(150)]);
    shot(&b, "flight_00_plane");
    act(&mut b, &[StepInput::hold(&["f"], 1), StepInput::wait(12)]);
    shot(&b, "flight_01_out");
    act(&mut b, &[StepInput::hold(&["w"], 60)]);
    shot(&b, "flight_02_fall");
    act(&mut b, &[look(&["w"], 400, 0, 5), look(&["w"], 0, 0, 1)]);
    shot(&b, "flight_03_fall_aside");
    act(&mut b, &[StepInput::hold(&["w"], 1), look(&["w"], 0, 127, 9), look(&["w"], 0, 0, 1)]);
    shot(&b, "flight_04_fall_down");
    act(&mut b, &[StepInput::hold(&["w", "LeftShift"], 30)]);
    shot(&b, "flight_05_dive");
    while b.aloft().is_some_and(|m| m > 249.0) {
        act(&mut b, &[StepInput::hold(&["w"], 1)]);
    }
    act(&mut b, &[StepInput::hold(&["w"], 16)]);
    shot(&b, "flight_06_opens");
    act(&mut b, &[StepInput::hold(&["w"], 50)]);
    shot(&b, "flight_07_canopy");
    act(&mut b, &[look(&["w"], 400, 0, 5), look(&["w"], 0, 0, 1)]);
    shot(&b, "flight_08_canopy_aside");
    act(&mut b, &[StepInput::hold(&["w"], 1), look(&["w"], 0, 127, 9), look(&["w"], 0, 0, 1)]);
    shot(&b, "flight_09_canopy_down");
    act(&mut b, &[StepInput::hold(&["w"], 1), look(&["w"], 500, 0, 8), look(&["w"], 0, 0, 1)]);
    shot(&b, "flight_10_canopy_behind");
    for (high, name) in [(60.0, "11_low"), (20.0, "12_lower"), (3.0, "13_last_metres")] {
        while b.aloft().is_some_and(|m| m > high) {
            act(&mut b, &[StepInput::hold(&["w"], 1)]);
        }
        shot(&b, &format!("flight_{name}"));
    }
    while b.aloft().is_some() {
        act(&mut b, &[StepInput::hold(&["w"], 1)]);
    }
    for (k, n) in [0, 5, 6, 8, 12, 25].into_iter().enumerate() {
        if n > 0 {
            act(&mut b, &[StepInput::wait(n)]);
        }
        shot(&b, &format!("flight_{}_landing", k + 14));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(3).is_some_and(|n| n == "flight") {
        return flight(args[1].parse().expect("SEED"), &args[2]);
    }
    if let Some(what) = args.get(3).filter(|n| n.as_str() == "moves").and(args.get(4)) {
        return moves(args[1].parse().expect("SEED"), &args[2], what, args.get(5).is_some());
    }
    let game = Battle::new(args[1].parse().expect("SEED"), BattleConfig { bots: 1, ..BattleConfig::official_close() });
    let mut s = Studio { game, folder: args[2].clone(), only: args.get(3).cloned().unwrap_or_default() };
    s.game.set_down(2040.0, 2040.0, 0.0);
    let clear = |b: &Battle, a: [f32; 3], c: [f32; 3]| !b.blocked(a, c) && b.free(a[0], a[2]);
    let houses = s.game.houses.clone();
    let seen = |b: &Battle, o: &Opening, far: f32, along: f32| clear(b, beside(o, far, along, 0.2), beside(o, 0.3, 0.0, 0.0));
    // Two houses of each kind, from a corner.
    for (name, blind) in [("glazed", false), ("blind", true)] {
        let of = houses.iter().filter(|h| h.openings.iter().all(|o| !o.window) == blind).filter_map(|h| h.openings.iter().filter(|o| o.storey == 0).find(|o| seen(&s.game, o, 9.0, 5.0)).map(|o| (h, o)));
        for (k, (h, o)) in of.step_by(7).take(4).collect::<Vec<_>>().into_iter().enumerate() {
            let mid = [(h.lo[0] + h.hi[0]) / 2.0, h.floor + 1.8 * h.storeys as f32, (h.lo[1] + h.hi[1]) / 2.0];
            s.takes(&format!("house_{name}_{k}"), beside(o, 9.0, 5.0, 0.6), mid);
        }
    }
    // A pane before it breaks, while its pieces fall, and after.
    let o = *houses.iter().flat_map(|h| &h.openings).find(|o| o.window && o.storey == 0 && seen(&s.game, o, 3.6, 1.6) && seen(&s.game, o, 5.0, 0.0)).expect("a window");
    let (eye, to) = (beside(&o, 3.6, 1.6, 0.2), beside(&o, 0.0, 0.0, -0.4));
    s.takes("pane_0_whole", eye, to);
    let me = &mut s.game.fighters[0];
    let from = beside(&o, -2.0, 0.0, -1.55);
    (me.x, me.y, me.z, me.yaw, me.pitch, me.armed, me.mag) = (from[0], from[1], from[2], o.out, 0.0, true, 30);
    s.game.act(&[StepInput { buttons: vec!["0".into()], ..Default::default() }]).expect("a lawful act");
    for (k, steps) in [2, 5, 8, 60].into_iter().enumerate() {
        s.game.act(&[StepInput::wait(steps)]).expect("a lawful act");
        s.takes(&format!("pane_{}_{steps}", k + 1), eye, to);
    }
    // A single door and a double one, whose leaves are moved each by itself: from outside, from the room, and as he sees it who opens it.
    for (name, two) in [("single", false), ("double", true)] {
        let good = |o: &&Opening| { let leaves = s.game.leaves(o); !o.window && (leaves.len() == 2) == two && clear(&s.game, beside(o, 3.4, 1.4, 0.2), beside(o, 0.5, 0.0, 0.0)) && clear(&s.game, beside(o, 1.4, 0.0, -0.2), beside(o, 0.5, 0.0, 0.0)) && !s.game.loot.iter().any(|l| (l.x - o.at[0]).hypot(l.z - o.at[2]) < 5.0) };
        let Some(o) = houses.iter().flat_map(|h| &h.openings).filter(good).nth(1).copied() else { continue };
        let leaves = s.game.leaves(&o);
        let ways: &[(&str, &[(usize, f32)])] = if two { &[("0_shut", &[]), ("1_left", &[(0, 1.0)]), ("2_right", &[(1, 1.0)]), ("3_both", &[(0, 1.0), (1, 1.0)])] } else { &[("0_shut", &[]), ("1_half", &[(0, 0.5)]), ("2_open", &[(0, 1.0)])] };
        for (how, open) in ways {
            for d in &leaves {
                s.game.sets_door(*d, 0.0);
            }
            for (k, part) in *open {
                s.game.sets_door(leaves[*k], *part);
            }
            s.takes(&format!("door_{name}_{how}_a_outside"), beside(&o, 3.4, 1.4, 0.3), beside(&o, 0.0, 0.0, 0.0));
            s.takes(&format!("door_{name}_{how}_b_inside"), beside(&o, -3.2, 0.9, 0.3), beside(&o, 0.0, 0.0, 0.0));
            let was = s.game.fighters[0].clone();
            let from = beside(&o, 1.5, if two { 0.4 } else { 0.0 }, -1.2);
            let me = &mut s.game.fighters[0];
            (me.x, me.y, me.z, me.yaw, me.pitch) = (from[0], from[1], from[2], o.out + std::f32::consts::PI, 0.0);
            s.game.third = true;
            if format!("door_{name}").starts_with(&s.only) || s.only.starts_with("door") {
                save(&s.game, &s.folder, &format!("door_{name}_{how}_c_own"));
            }
            s.game.fighters[0] = was;
        }
    }
}
