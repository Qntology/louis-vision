//! Somebody crouches or stands and goes before, back and to the sides with the rifle at his shoulder: `battle_poses SEED FOLDER` writes one picture for
//! every second step, aslant from before him (a), from the side (b), from before (f) and as he sees himself (c); and how he ducks, lies down and gets up again.

use sandbox_game::battleground::{Battle, BattleConfig, Repeat, StepInput};

fn save(b: &Battle, folder: &str, name: &str) {
    let f = b.clear_frame();
    std::fs::write(format!("{folder}/{name}.ppm"), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb].concat()).expect("the folder is there");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (seed, folder) = (args[1].parse::<u64>().expect("a seed"), &args[2]);
    let mut start = Battle::new(seed, BattleConfig { bots: 1, size_m: 800.0, ..BattleConfig::official_close() });
    // Nothing grows there that would hide his legs.
    start.sets_up(Vec::new());
    // Where it is flat and free for six metres about.
    let (x, z) = (0..4000u32).map(|k| (100.0 + (k % 60) as f32 * 10.0, 100.0 + (k / 60) as f32 * 9.0)).find(|(x, z)| {
        let h = start.land.height(*x, *z);
        h > 0.5 && (0..48).all(|a| { let (r, w) = (1.5 + (a % 4) as f32 * 1.5, a as f32 * 0.55); let (p, q) = (x + r * w.sin(), z + r * w.cos()); start.free(p, q) && (start.land.height(p, q) - h).abs() < 0.12 * r })
    }).expect("a free place");
    for (stance, low) in [("crouched", true), ("standing", false)] {
        for (way, key) in [("still", None), ("before", Some("w")), ("back", Some("s")), ("left", Some("a")), ("right", Some("d")), ("aslant", Some("wd")), ("backaslant", Some("sa"))] {
            for shoulders in [true, false] {
                if !shoulders && way != "before" && way != "left" { continue }
                let mut b = start.clone();
                b.set_down(x, z, 0.6);
                let me = &mut b.fighters[0];
                (me.armed, me.mag, me.spare, me.pitch) = (true, 30, 90, 0.0);
                if low { b.act(&[StepInput::hold(&["c"], 1), StepInput::wait(1)]).unwrap(); }
                let keys: Vec<String> = key.map(|k| k.chars().map(|c| c.to_string()).collect()).unwrap_or_default();
                let step = |n: u32| StepInput { keys: keys.clone(), buttons: if shoulders { vec!["1".into()] } else { vec![] }, repeat: Repeat(n), ..Default::default() };
                b.act(&[step(16)]).unwrap();
                // For a moving picture every step is drawn: `EVERY=1`.
                let every: u32 = std::env::var("EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
                for k in 0..if every == 1 { 45 } else { 8 } {
                    let me = b.player().clone();
                    let to = [me.x, me.y + if low { 0.62 } else { 0.95 }, me.z];
                    for (name, turn, far) in [("a", 0.75f32, 2.6f32), ("b", 1.57, 2.6), ("f", 0.0, 2.6)] {
                        let mut s = b.clone();
                        s.fighters[1] = me.clone();
                        let eye = [to[0] + (me.yaw + turn).sin() * far, to[1] + 0.35, to[2] + (me.yaw + turn).cos() * far];
                        let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
                        let cam = &mut s.fighters[0];
                        (cam.x, cam.y, cam.z, cam.yaw, cam.pitch, cam.stance) = (eye[0], eye[1] - 1.62, eye[2], d[0].atan2(d[2]), (d[1] / d[0].hypot(d[2])).atan(), 0);
                        cam.legs = Default::default();
                        s.third = false;
                        s.aiming = false;
                        save(&s, folder, &format!("{stance}_{way}_{}_{name}_{k:02}", if shoulders { "up" } else { "down" }));
                    }
                    if every > 1 && k % 4 == 0 { save(&b, folder, &format!("{stance}_{way}_{}_c_{k}", if shoulders { "up" } else { "down" })); }
                    let was = (me.x, me.z);
                    b.act(&[step(every)]).unwrap();
                    let now = b.player();
                    if k == 0 { println!("{stance} {way} shouldered {shoulders}: {:.2} m/s, shouldered now {}, stance {}, sees from {:?}", (now.x - was.0).hypot(now.z - was.1) * 30.0 / every as f32, b.shouldered, now.stance, b.camera()); }
                }
            }
        }
    }
    // From one stance to the next and back, and from going to standing.
    let mut b = start.clone();
    b.set_down(x, z, 0.6);
    (b.fighters[0].armed, b.fighters[0].mag, b.fighters[0].pitch) = (true, 30, 0.0);
    b.act(&[StepInput::wait(10)]).unwrap();
    let mut n = 0;
    for (keys, steps) in [(vec!["c"], 12), (vec!["c"], 12), (vec!["z"], 26), (vec!["z"], 26), (vec!["w"], 14), (vec![], 14)] {
        for k in 0..steps {
            let input = StepInput { keys: if k == 0 || keys == ["w"] { keys.iter().map(|k| k.to_string()).collect() } else { vec![] }, ..Default::default() };
            b.act(&[input]).unwrap();
            if k % 2 == 1 {
                let me = b.player().clone();
                let to = [me.x, start.land.height(me.x, me.z) + 0.8, me.z];
                let mut s = b.clone();
                s.fighters[1] = me.clone();
                let eye = [to[0] + (me.yaw + 1.3).sin() * 3.0, to[1] + 0.3, to[2] + (me.yaw + 1.3).cos() * 3.0];
                let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
                let cam = &mut s.fighters[0];
                (cam.x, cam.y, cam.z, cam.yaw, cam.pitch, cam.stance) = (eye[0], eye[1] - 1.62, eye[2], d[0].atan2(d[2]), (d[1] / d[0].hypot(d[2])).atan(), 0);
                cam.legs = Default::default();
                s.third = false;
                save(&s, folder, &format!("change_{n:02}"));
                n += 1;
            }
        }
    }
}
