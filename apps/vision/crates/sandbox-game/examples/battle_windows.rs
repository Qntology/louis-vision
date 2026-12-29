//! Windows, vaults, falls, landings and doors to look at: `battle_windows SEED FOLDER [NAME]` writes pictures from the side as PPM, only those whose
//! name begins with NAME if one is given. Somebody else does what is shown, and the player stands by and looks.

use sandbox_game::battleground::rooms::Opening;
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
        let was = self.game.fighters[0].clone();
        let me = &mut self.game.fighters[0];
        (me.x, me.y, me.z, me.yaw, me.pitch) = (eye[0], eye[1] - 1.62, eye[2], d[0].atan2(d[2]), (d[1] / d[0].hypot(d[2])).atan());
        self.game.third = false;
        let f = self.game.clear_frame();
        std::fs::write(format!("{}/{name}.ppm", self.folder), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb].concat()).expect("the folder is there");
        self.game.fighters[0] = was;
    }
}

/// A place beside an opening: so far out of it, and so far along the wall.
fn beside(o: &Opening, out: f32, along: f32, up: f32) -> [f32; 3] {
    let (s, c) = o.out.sin_cos();
    [o.at[0] + s * out + c * along, o.at[1] + up, o.at[2] + c * out - s * along]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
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
}
