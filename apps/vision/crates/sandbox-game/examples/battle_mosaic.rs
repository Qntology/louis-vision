//! The mosaic over heads, as people see it and as the eye does not: `battle_mosaic SEED FOLDER` writes pairs of pictures, `eye_*` what the player gets and
//! `people_*` what a screen or a film shows, of four people near by through the camera on his chest and over his shoulder, and says how long each takes.

use sandbox_game::battleground::{Battle, BattleConfig};
use sandbox_game::render::GameFrame;

fn save(f: GameFrame, file: &str) {
    std::fs::write(file, [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb].concat()).expect("the folder is there");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (seed, folder) = (args[1].parse::<u64>().expect("a seed"), &args[2]);
    for (name, chest) in [("chest", true), ("plain", false)] {
        let mut b = Battle::new(seed, BattleConfig { size_m: 400.0, bots: 6, like: false, body_camera: chest, ..BattleConfig::field() });
        b.third = false;
        b.loot.clear();
        let flat = |x: f32, z: f32| (0..40).all(|a| { let (r, w) = (1.0 + (a % 8) as f32, a as f32 * 0.7); b.free(x + r * w.sin(), z + r * w.cos()) && (b.land.height(x + r * w.sin(), z + r * w.cos()) - b.land.height(x, z)).abs() < 0.5 });
        let (x, z) = (0..3000u32).map(|n| (60.0 + (n % 56) as f32 * 5.0, 60.0 + (n / 56) as f32 * 5.0)).find(|(x, z)| b.land.height(*x, *z) > 0.8 && flat(*x, *z)).expect("a free place");
        b.set_down(x, z, 0.6);
        let yaw = b.fighters[0].yaw;
        // Far, to which side, and how he is turned from the camera; the last shows his back.
        for (k, (far, aside, turned, helmet)) in [(2.0f32, -0.34f32, 0.2f32, false), (2.8, 0.02, -0.5, true), (4.2, 0.36, 1.2, false), (3.4, -0.66, 2.9, false), (7.0, 0.2, 0.0, false)].into_iter().enumerate() {
            let (tx, tz) = (x + (yaw + aside).sin() * far, z + (yaw + aside).cos() * far);
            let y = b.land.surface(tx, tz);
            let him = &mut b.fighters[k + 1];
            (him.x, him.y, him.z, him.yaw, him.stance, him.helmet, him.armed, him.alive) = (tx, y, tz, yaw + aside + std::f32::consts::PI + turned, 0, helmet, k != 2, true);
        }
        let took = |f: &dyn Fn() -> GameFrame| { let t = std::time::Instant::now(); let f = f(); (f, t.elapsed().as_secs_f32() * 1000.0) };
        let _ = b.clear_frame();
        let ((eye, a), (people, c)) = (took(&|| b.clear_frame()), took(&|| b.for_people()));
        let differ = eye.rgb.chunks_exact(3).zip(people.rgb.chunks_exact(3)).filter(|(a, b)| a != b).count();
        println!("{name}: for the eye {a:.0} ms, for people {c:.0} ms, {differ} points differ");
        save(eye, &format!("{folder}/eye_{name}.ppm"));
        save(people, &format!("{folder}/people_{name}.ppm"));
    }
}
