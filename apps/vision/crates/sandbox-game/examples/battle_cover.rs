//! The sense for cover and what is done with it: `battle_cover sense|up FIRST_SEED TIMES [STEPS] [PICTURES]`, one line of JSON a look.
//! BATTLE_TRY is as ever; `strange` as a word of BATTLE_LIGHT draws in light nobody was taught, `streamed` as a stream leaves it.
//! PICTURES: a folder; there the later picture and its depth are written as raw numbers for a program that draws them.

use rayon::prelude::*;
use sandbox_game::battleground::cover_drills::{at_cover, awkward, clears, hold, measure, measure_here, set_at_cover, shows_of, Awkward, Begins, How};
use sandbox_game::battleground::cover_sense::{DEPTH_H, DEPTH_W};
use sandbox_game::battleground::world::{films, Block, Solid};
use sandbox_game::battleground::{Battle, BattleConfig, Level, Repeat, StepInput};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (first, times): (u64, u64) = (args[2].parse()?, args[3].parse()?);
    let light = std::env::var("BATTLE_LIGHT").unwrap_or_default();
    let config = BattleConfig { strange: light.contains("strange"), ..if light.contains("field") { BattleConfig::field() } else { BattleConfig::official_close() } };
    let streamed = light.contains("streamed");
    match args[1].as_str() {
        // `close`: where the duels begin, right behind a thing.
        // `pushed`: something close behind him; `cut`: something stops the step; `car`: a parked car before him.
        how @ ("sense" | "up" | "close" | "pushed" | "cut" | "car") => {
            let steps = args.get(4).map_or(Ok(4), |s| s.parse::<u32>())?;
            for seed in first..first + times {
                let config = BattleConfig { streamed, ..config };
                let (m, p, _) = if how == "close" {
                    let Ok((mut b, _)) = set_at_cover(seed, config, Level::High, Begins { beside: 0.0, told: false, after_s: 0.0 }) else { continue };
                    if light.contains("left") {
                        // Further behind it, where its own back hides what it has to know most.
                        let me = &mut b.fighters[0];
                        (me.x, me.z) = (me.x - 0.9 * me.yaw.cos(), me.z + 0.9 * me.yaw.sin());
                    }
                    if light.contains("low") {
                        b.act_unseen(&[StepInput::hold(&["c"], 1), StepInput::wait(10)]).map_err(anyhow::Error::msg)?;
                    }
                    measure_here(seed, b, false, steps)
                } else if let Some(what) = match how { "pushed" => Some(Awkward::Pushed), "cut" => Some(Awkward::Cut), "car" => Some(Awkward::Car), _ => None } {
                    let Some(b) = awkward(seed, config, what) else { continue };
                    // An even seed steps to the right.
                    measure_here(if what == Awkward::Cut { seed * 2 } else { seed }, b, false, steps)
                } else {
                    measure(seed, config, how == "up", steps)
                };
                println!("{}", serde_json::to_string(&m)?);
                if let Some(out) = args.get(5) {
                    std::fs::write(format!("{out}/{seed}_before.rgb"), &p.before.rgb)?;
                    std::fs::write(format!("{out}/{seed}_after.rgb"), &p.after.rgb)?;
                    let depth = p.seen.map_or(vec![f32::NAN; DEPTH_W * DEPTH_H], |s| s.depth);
                    std::fs::write(format!("{out}/{seed}_depth.f32"), depth.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
                    std::fs::write(format!("{out}/{seed}.json"), serde_json::to_string(&m)?)?;
                }
            }
        }
        // The first looks of a duel that begins three metres beside a wall: `battle_cover beside FIRST TIMES STEPS TURN [PICTURES]`, TURN from the way to him,
        // with the two ends of that wall as they truly stand, from the player's own feet as [`Upright`] says them.
        "beside" => {
            let (steps, turn): (u32, f32) = (args[4].parse()?, args[5].parse()?);
            for seed in (first..first + times).filter(|s| s % 5 == 3 || std::env::var_os("COVER_WALLS").is_none()) {
                let Ok((mut b, cover)) = set_at_cover(seed, BattleConfig { streamed, ..config }, Level::High, Begins { beside: 3.0, told: false, after_s: 0.0 }) else { continue };
                b.fighters[1].armed = false;
                b.fighters[0].yaw += turn;
                // To the right only if it looks to the right of him.
                let (m, p, b) = measure_here(if turn > 0.5 { 2 } else { 1 }, b, false, steps);
                let me = b.player();
                let mine = cover.place.wall.map(|ends| ends.map(|e| { let (dx, dz) = (e[0] - me.x, e[1] - me.z); [dx * me.yaw.cos() - dz * me.yaw.sin(), dx * me.yaw.sin() + dz * me.yaw.cos()] }));
                let walls = p.seen.as_ref().map(|s| s.walls.clone()).unwrap_or_default();
                println!("{}", serde_json::json!({ "seed": seed, "kind": cover.kind, "looks": m, "wall": mine, "walls": walls }));
                if let Some(out) = args.get(6) {
                    std::fs::write(format!("{out}/{seed}_after.rgb"), &p.after.rgb)?;
                    let depth = p.seen.map_or(vec![f32::NAN; DEPTH_W * DEPTH_H], |s| s.depth);
                    std::fs::write(format!("{out}/{seed}_depth.f32"), depth.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
                }
            }
        }
        // Somebody behind a post leans to one side and the other: from before him, from his side, over his shoulder and by his eye. PICTURES is needed.
        "lean" => {
            let out = args.get(5).expect("a folder");
            for (name, keys, low) in [("right", "e", false), ("left", "q", false), ("rightlow", "e", true), ("out", "de", false)] {
                let mut b = Battle::new(first, BattleConfig { bots: 1, size_m: 300.0, like: false, ..config });
                b.sets_up(vec![Block { lo: [149.75, 151.0], hi: [150.25, 151.5], y: [-5.0, 60.0], solid: Solid::Trunk }]);
                b.set_down(150.0, 150.3, 0.0);
                let me = &mut b.fighters[0];
                (me.armed, me.mag, me.spare) = (true, 30, 90);
                (b.fighters[1].x, b.fighters[1].z) = (20.0, 20.0);
                b.act(&[StepInput::hold(if low { &["c"] } else { &["b"] }, 1), StepInput { buttons: vec!["1".into()], repeat: Repeat(14), ..Default::default() }]).map_err(anyhow::Error::msg)?;
                for k in 0..8 {
                    let me = b.player().clone();
                    for (view, turn, far) in [("before", 0.0f32, 3.4f32), ("beside", 1.4, 2.6), ("aslant", 0.6, 3.0)] {
                        let to = [me.x, me.y + if low { 0.8 } else { 1.1 }, me.z];
                        let mut s = b.clone();
                        s.fighters[1] = me.clone();
                        let eye = [to[0] + turn.sin() * far, to[1] + 0.3, to[2] + turn.cos() * far];
                        let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
                        let cam = &mut s.fighters[0];
                        (cam.x, cam.y, cam.z, cam.yaw, cam.pitch, cam.stance, cam.lean) = (eye[0], eye[1] - 1.62, eye[2], d[0].atan2(d[2]), (d[1] / d[0].hypot(d[2])).atan(), 0, 0.0);
                        cam.legs = Default::default();
                        (s.third, s.aiming) = (false, false);
                        std::fs::write(format!("{out}/lean_{name}_{view}_{k}.rgb"), &s.clear_frame().rgb)?;
                    }
                    std::fs::write(format!("{out}/lean_{name}_shoulder_{k}.rgb"), &b.clear_frame().rgb)?;
                    let mut s = b.clone();
                    s.third = false;
                    std::fs::write(format!("{out}/lean_{name}_eye_{k}.rgb"), &s.clear_frame().rgb)?;
                    let held: Vec<String> = if k < 4 { keys.chars().map(|c| c.to_string()).collect() } else { Vec::new() };
                    b.act(&[StepInput { keys: held, buttons: vec!["1".into()], repeat: Repeat(2), ..Default::default() }]).map_err(anyhow::Error::msg)?;
                }
            }
        }
        // Duels at a cover: `battle_cover duel FIRST TIMES now|steps|leans told|sense BESIDE [LEVEL]`.
        "duel" => {
            let how = match args[4].as_str() { "now" => How::Now, "steps" => How::Steps, "leans" => How::Leans, "flees" => How::Flees, other => anyhow::bail!("now, steps, leans; not {other}") };
            let begins = Begins { told: args[5] == "told", beside: args[6].parse()?, after_s: std::env::var("COVER_AFTER").map_or(Ok(0.0), |v| v.parse())? };
            // COVER_WALLS: only the seeds that are put at the corner of a house.
            let walls = std::env::var_os("COVER_WALLS").is_some();
            let level = Level::from_id(args.get(7).map_or("high", String::as_str)).expect("low, middle, high");
            let config = BattleConfig { streamed, ..config };
            let all: Vec<_> = (first..first + times).into_par_iter().filter(|seed| !walls || seed % 5 == 3).filter_map(|seed| at_cover(seed, config, level, how, begins, |b, p| {
                if std::env::var_os("COVER_SAYS").is_some() {
                    let (me, he) = (b.player(), &b.fighters[1]);
                    eprintln!("t{} clears {:.2?} me {:.1},{:.1} yaw {:.2} lean {:.1} stance {} hp {:.0} mag {} | he {:.1},{:.1} hp {:.0} lean {:.1} | shows {:.2} he {:.2} | {}", b.step, clears(b, 1), me.x, me.z, me.yaw, me.lean, me.stance, me.health, me.mag, he.x, he.z, he.health, he.lean, shows_of(b, 0, he.eye()), shows_of(b, 1, me.eye()), p.behind.says());
                }
            }).map_err(|e| eprintln!("{seed}: {e}")).ok()).collect();
            for f in all {
                println!("{}", serde_json::to_string(&f)?);
            }
        }
        // One duel as pictures: `battle_cover strip SEED 1 FROM FOLDER TO told|sense`, every second step from FROM to TO, over his shoulder and from his side.
        "strip" => {
            let (from, to, out) = (args[4].parse::<u64>()?, args[6].parse::<u64>()?, args[5].clone());
            films(Box::new(move |b: &Battle, _: &[i16]| {
                if !(from..to).contains(&b.step) || b.step % 2 != 0 {
                    return;
                }
                let me = b.player().clone();
                let mut s = b.clone();
                s.signs_only = false;
                std::fs::write(format!("{out}/lean_{first}_shoulder_{}.rgb", b.step), &s.clear_frame().rgb).expect("the folder is there");
                s.fighters[1] = me.clone();
                for (name, turn, far) in [("aslant", 0.75f32, 4.2f32), ("behind", 2.7, 4.0)] {
                    let to = [me.x, me.y + 1.0, me.z];
                    let eye = [to[0] + (me.yaw + turn).sin() * far, to[1] + 0.5, to[2] + (me.yaw + turn).cos() * far];
                    let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
                    let cam = &mut s.fighters[0];
                    (cam.x, cam.y, cam.z, cam.yaw, cam.pitch, cam.stance, cam.lean) = (eye[0], eye[1] - 1.62, eye[2], d[0].atan2(d[2]), (d[1] / d[0].hypot(d[2])).atan(), 0, 0.0);
                    cam.legs = Default::default();
                    (s.third, s.aiming) = (false, false);
                    std::fs::write(format!("{out}/lean_{first}_{name}_{}.rgb", b.step), &s.clear_frame().rgb).expect("the folder is there");
                }
            }));
            let begins = Begins { told: args[7] == "told", beside: std::env::var("COVER_BESIDE").map_or(Ok(0.0), |v| v.parse())?, after_s: std::env::var("COVER_AFTER").map_or(Ok(0.0), |v| v.parse())? };
            println!("{}", serde_json::to_string(&at_cover(first, config, Level::High, How::Leans, begins, |_, _| {}).map_err(anyhow::Error::msg)?)?);
        }
        // Two minutes at a place: `battle_cover hold FIRST TIMES WORDS [LEVEL]`, WORDS as in BATTLE_TRY; `ships`: no word, `none`: no rule of cover.
        "hold" => {
            let level = Level::from_id(args.get(5).map_or("high", String::as_str)).expect("low, middle, high");
            let config = BattleConfig { streamed, ..config };
            let all: Vec<_> = (first..first + times).into_par_iter().filter_map(|seed| hold(seed, config, level, &args[4], light.contains("bare"), |b, p| {
                if std::env::var_os("COVER_SAYS").is_some() {
                    let me = b.player();
                    let near = (1..b.fighters.len()).filter(|i| b.fighters[*i].alive).min_by(|i, j| { let far = |i: usize| (b.fighters[i].x - me.x).hypot(b.fighters[i].z - me.z); far(*i).total_cmp(&far(*j)) });
                    let he = near.map(|i| { let f = &b.fighters[i]; let (dx, dz) = (f.x - me.x, f.z - me.z); format!("he {i} at {:.0} m way {:.2} hp {:.0} shows {:.2} clears {:.2?} sees me {}", dx.hypot(dz), dx.atan2(dz), f.health, shows_of(b, i, me.eye()), clears(b, i), b.sees(i, 0, 95.0)) });
                    eprintln!("t{} me {:.1},{:.1} yaw {:.2} stance {} lean {:.1} hp {:.0} mag {} still {:.0} covered {:.0} hits {} | {} | {}", b.step, me.x, me.z, me.yaw, me.stance, me.lean, me.health, me.mag, b.truth().still_s, b.truth().still_covered_s, b.truth().hits, he.unwrap_or_default(), p.behind.says());
                }
            }).map_err(|e| eprintln!("{seed}: {e}")).ok()).collect();
            for f in all {
                println!("{}", serde_json::to_string(&f)?);
            }
        }
        other => anyhow::bail!("sense, up, close, lean, duel, strip, hold; not {other}"),
    }
    Ok(())
}
