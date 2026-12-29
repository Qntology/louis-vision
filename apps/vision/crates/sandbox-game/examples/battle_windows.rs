//! Windows, vaults, falls, landings and doors to look at: `battle_windows SEED FOLDER [NAME]` writes pictures from the side as PPM, only those whose
//! name begins with NAME if one is given. Somebody else does what is shown, and the player stands by and looks.

use sandbox_game::battleground::land::Cover;
use sandbox_game::battleground::rooms::Opening;
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};

struct Studio {
    game: Battle,
    folder: String,
    only: String,
    /// What the player did last is done by somebody else in the picture.
    acts: bool,
}

impl Studio {
    /// The player looks from `eye` to `to`, both in the world.
    fn takes(&mut self, name: &str, eye: [f32; 3], to: [f32; 3]) {
        if !name.starts_with(&self.only) {
            return;
        }
        let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
        let was = self.game.fighters.clone();
        if self.acts {
            self.game.fighters[1] = was[0].clone();
        }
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

/// Nothing grows there that would hide his feet.
fn bare(b: &Battle, p: [f32; 2]) -> bool {
    b.land.height(p[0], p[1]) > 0.6 && matches!(b.land.cover(p[0], p[1]), Cover::Sand | Cover::Village | Cover::Road)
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
    let game = Battle::new(args[1].parse().expect("SEED"), BattleConfig { bots: 1, ..BattleConfig::official_close() });
    let mut s = Studio { game, folder: args[2].clone(), only: args.get(3).cloned().unwrap_or_default(), acts: false };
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
    // A door that is shut, half way and open, from outside and from the room.
    let doorway = houses.iter().flat_map(|h| &h.openings).filter(|o| !o.window && s.game.door_shut(o) && clear(&s.game, beside(o, 3.4, 1.4, 0.2), beside(o, 0.5, 0.0, 0.0))).nth(2).copied();
    if let Some(o) = doorway {
        let me = &mut s.game.fighters[0];
        let from = beside(&o, 1.4, 0.0, -1.2);
        (me.x, me.y, me.z, me.yaw, me.pitch) = (from[0], from[1], from[2], o.out + std::f32::consts::PI, 0.0);
        s.game.act(&[StepInput::wait(1)]).expect("a lawful act");
        let own = s.game.clear_frame();
        if "door_own".starts_with(&s.only) {
            std::fs::write(format!("{}/door_own.ppm", s.folder), [format!("P6 {} {} 255\n", own.width, own.height).into_bytes(), own.rgb].concat()).expect("the folder is there");
        }
        for (k, name) in ["shut", "half", "open"].into_iter().enumerate() {
            if k > 0 {
                s.game.act(&[if k == 1 { StepInput::hold(&["f"], 6) } else { StepInput::wait(20) }]).expect("a lawful act");
            }
            s.takes(&format!("door_{k}_{name}"), beside(&o, 3.4, 1.4, 0.3), beside(&o, 0.0, 0.0, 0.0));
            s.takes(&format!("door_{k}_{name}_inside"), beside(&o, -3.2, 0.9, 0.3), beside(&o, 0.0, 0.0, 0.0));
        }
    }
    // Over the sill of the ground floor, in and out; and out of the upper floor. With and without a rifle.
    s.acts = true;
    let windows: Vec<Opening> = houses.iter().flat_map(|h| &h.openings).filter(|o| o.window).copied().collect();
    let press = |keys: &[&str], n: u32| StepInput::hold(keys, n);
    for (name, storey, inwards, armed) in [("vault_out", 0, false, false), ("vault_in", 0, true, true), ("fall", 1, false, false), ("fall_armed", 1, false, true)] {
        let begin = |o: &Opening| beside(o, if inwards { 0.75 } else { -0.75 }, 0.0, -1.6);
        let eye = |o: &Opening| if storey == 1 { beside(o, 4.6, 4.2, -2.6) } else { beside(o, 3.0, 2.2, 0.1) };
        let Some(o) = windows.iter().filter(|o| o.storey == storey).filter(|o| { let p = begin(o); s.game.room_for(p) && s.game.room_for(beside(o, 0.9, 0.0, -1.6 - 3.25 * storey as f32)) && clear(&s.game, eye(o), beside(o, 0.3, 0.0, 0.0)) }).nth(1).copied() else { continue };
        let from = begin(&o);
        let me = &mut s.game.fighters[0];
        (me.x, me.y, me.z, me.pitch, me.armed, me.mag, me.health) = (from[0], from[1], from[2], 0.0, armed, 30, 100.0);
        me.yaw = o.out + if inwards { std::f32::consts::PI } else { 0.0 };
        s.game.act(&[StepInput::wait(2)]).expect("a lawful act");
        s.game.act(&[press(&["Space"], 1)]).expect("a lawful act");
        let last = if storey == 1 { 76 } else { 30 };
        for k in 1..=last {
            let show = if storey == 1 { k >= 20 && k % 4 == 0 } else { k % 3 == 0 };
            if show {
                let p = s.game.player().chest();
                let to = if storey == 1 { [p[0], p[1].min(o.at[1]) - 0.2, p[2]] } else { beside(&o, 0.0, 0.0, -0.5) };
                s.takes(&format!("{name}_{k:02}"), eye(&o), to);
            }
            s.game.act(&[StepInput::wait(1)]).expect("a lawful act");
        }
    }
    // Down from higher: a roll and a hard landing, beside each other in time.
    let flat = |b: &Battle, p: [f32; 2]| (-6..=6).flat_map(|d| [(0.0, d as f32), (d as f32, 0.0)]).all(|(x, z)| b.free(p[0] + x, p[1] + z) && (b.land.height(p[0] + x, p[1] + z) - b.land.height(p[0], p[1])).abs() < 0.4);
    let at = (0..90_000).map(|k| [400.0 + (k % 300) as f32 * 11.0, (k / 300) as f32 * 11.0 + 400.0]).find(|p| bare(&s.game, *p) && flat(&s.game, *p)).expect("an open place");
    let ground = s.game.land.height(at[0], at[1]);
    for (name, high, keys) in [("roll", 4.6, vec!["w"]), ("hard", 8.6, vec![])] {
        let me = &mut s.game.fighters[0];
        (me.x, me.y, me.z, me.yaw, me.armed, me.health) = (at[0], ground + high, at[1], 0.0, false, 100.0);
        let steps = ((high * 2.0 / 9.8f32).sqrt() * 30.0) as u32;
        for k in 0..steps + 44 {
            if k + 2 > steps && (k + 2 - steps) % if name == "roll" { 3 } else { 4 } == 0 {
                let p = s.game.player().chest();
                s.takes(&format!("{name}_{k:02}"), [at[0] + 4.2, ground + 1.5, p[2]], [at[0], ground + 0.8, p[2]]);
            }
            s.game.act(&[press(&keys, 1)]).expect("a lawful act");
        }
    }
}
