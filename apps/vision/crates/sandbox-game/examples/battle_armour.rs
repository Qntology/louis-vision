//! Pictures of armour and kicks, drawn on our own island: `battle_armour SEED FOLDER wear|lies|breaks|kick|signs`. The helmets and vests of three levels new, worn and
//! nearly broken; the same as they lie there; one that breaks; a door kicked in, step by step from the side, aslant and as the kicker sees it; the plates.

use sandbox_game::battleground::armour::Kit;
use sandbox_game::battleground::world::LootKind;
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};
use sandbox_game::render::GameFrame;

fn save(f: &GameFrame, [x, y, w, h]: [usize; 4], folder: &str, name: &str) {
    let rgb: Vec<u8> = (y..y + h).flat_map(|r| f.rgb[(r * f.width as usize + x) * 3..][..w * 3].to_vec()).collect();
    std::fs::write(format!("{folder}/{name}.ppm"), [format!("P6 {w} {h} 255\n").into_bytes(), rgb].concat()).expect("the folder is there");
}

/// Looks from one place at another.
fn looks(b: &mut Battle, eye: [f32; 3], to: [f32; 3]) {
    let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
    let cam = &mut b.fighters[0];
    (cam.x, cam.y, cam.z, cam.yaw, cam.pitch, cam.stance) = (eye[0], eye[1] - 1.62, eye[2], d[0].atan2(d[2]), (d[1] / d[0].hypot(d[2])).atan(), 0);
    (cam.legs, cam.boots) = (Default::default(), Default::default());
    (b.third, b.aiming) = (false, false);
}

/// `battle_armour duels|doors|matches FIRST_SEED TIMES [LEVEL [SECONDS]]`: one line of JSON for every duel by the armour of both, every fight at a door
/// (armour_drills.rs), or every match of a player told what there is, up to so many seconds.
fn counts(args: &[String]) {
    use rayon::prelude::*;
    use sandbox_game::battleground::armour_drills::{at_a_door, duel};
    use sandbox_game::battleground::Level;
    let (first, times): (u64, u64) = (args[2].parse().unwrap(), args[3].parse().unwrap());
    let level = args.get(4).map_or(Level::High, |id| Level::from_id(id).expect("low, middle, high"));
    let config = BattleConfig::official_close();
    if args[1] == "doors" {
        for behind in [0.8f32, 1.8, 3.0] {
            for kicks in [true, false] {
                (first..first + times).into_par_iter().for_each(|seed| match at_a_door(seed, BattleConfig { kicks_doors: kicks, ..config }, behind) {
                    Ok(end) => println!("{}", serde_json::json!({"behind": behind, "kicks": kicks, "end": end})),
                    Err(e) => eprintln!("{seed}: {e}"),
                });
            }
        }
        return;
    }
    if args[1] == "matches" {
        use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
        let until = args.get(5).map_or(u64::MAX, |s| s.parse::<u64>().expect("seconds") * 30);
        (first..first + times).into_par_iter().for_each(|seed| {
            let mut game = Battle::new(seed, BattleConfig { bots_play: level, ..config });
            let mut player = Survivor::of(&game.config);
            player.thinks = 2;
            play_on(&mut game, &mut player, &mut sandbox_game::battleground::senses::Numb, until, Told { people: true, things: true, ways: true, sounds: true }, false).expect("lawful acts");
            let mut end = serde_json::to_value(game.truth()).expect("numbers");
            end.as_object_mut().expect("a match").remove("under_fire");
            (end["seed"], end["helmet"], end["vest"]) = (seed.into(), game.player().helmet.into(), game.player().vest.into());
            println!("{end}");
        });
        return;
    }
    for (mine, his) in [(None, None), (Some(1), Some(1)), (Some(2), Some(2)), (Some(3), Some(3)), (Some(2), Some(1)), (Some(2), Some(3)), (Some(3), Some(1)), (Some(1), Some(3))] {
        (first..first + times).into_par_iter().for_each(|seed| match duel(seed, config, level, mine, his) {
            Ok(end) => println!("{}", serde_json::json!({"mine": mine.unwrap_or(0), "his": his.unwrap_or(0), "end": end})),
            Err(e) => eprintln!("{seed}: {e}"),
        });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if ["duels", "doors", "matches"].contains(&args[1].as_str()) {
        return counts(&args);
    }
    let (seed, folder) = (args[1].parse::<u64>().expect("a seed"), args[2].as_str());
    let mut b = Battle::new(seed, BattleConfig { bots: 4, size_m: 800.0, ..BattleConfig::official_close() });
    let bare = |b: &mut Battle| { b.sets_up(Vec::new()); b.set_down(400.0, 400.0, 0.0); b.fighters.iter_mut().skip(1).for_each(|f| f.alive = false); };
    match args[3].as_str() {
        "wear" => {
            bare(&mut b);
            let far: f32 = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(1.7);
            for level in 1..=3u8 {
                for (state, part) in [("new", 1.0f32), ("worn", 0.5), ("last", 0.08)] {
                    for (view, turn) in [("front", 0.35f32), ("side", 1.7), ("back", 2.9)] {
                        let y = b.player().y;
                        let him = &mut b.fighters[1];
                        (him.x, him.y, him.z, him.yaw, him.alive, him.armed, him.health, him.fell, him.stance) = (400.0, 1.0, 404.0, 0.0, true, false, 100.0, None, 0);
                        for kind in [LootKind::Helmet, LootKind::Vest] {
                            let kit = Kit::new(kind, level);
                            him.puts(kind, Some(Kit { left: kit.left * part, visor: if state == "last" { 0.0 } else { kit.visor * part }, ..kit }));
                        }
                        let _ = y;
                        let floor = b.land.height(400.0, 404.0);
                        b.fighters[1].y = floor;
                        looks(&mut b, [400.0 + turn.sin() * far, floor + 1.62, 404.0 + turn.cos() * far], [400.0, floor + 1.38, 404.0]);
                        save(&b.clear_frame(), [352, 60, 320, 400], folder, &format!("wear_{level}_{state}_{view}"));
                    }
                }
            }
        }
        "lies" => {
            bare(&mut b);
            let floor = b.land.height(400.0, 402.0);
            for (row, kind) in [LootKind::Helmet, LootKind::Vest].into_iter().enumerate() {
                for level in 1..=3u8 {
                    b.lays_kit(kind, Kit::new(kind, level), [400.0 + (f32::from(level) - 2.0) * 0.6, floor, 402.0 + row as f32 * 0.7]);
                }
            }
            looks(&mut b, [400.0, floor + 1.4, 400.9], [400.0, floor, 402.2]);
            save(&b.clear_frame(), [152, 88, 720, 400], folder, "lies");
        }
        "breaks" => {
            bare(&mut b);
            let floor = b.land.height(400.0, 404.0);
            let him = &mut b.fighters[1];
            (him.x, him.y, him.z, him.yaw, him.alive, him.armed, him.health, him.fell) = (400.0, floor, 404.0, 0.0, true, false, 1000.0, None);
            him.puts(LootKind::Helmet, Some(Kit { left: 20.0, ..Kit::new(LootKind::Helmet, 1) }));
            him.lets_him_stand();
            looks(&mut b, [400.0, floor + 1.62, 401.8], [400.0, floor + 1.66, 404.0]);
            (b.fighters[0].armed, b.fighters[0].mag) = (true, 30);
            b.act_unseen(&[StepInput { buttons: vec!["0".into()], ..Default::default() }]).unwrap();
            for k in 0..8 {
                let mut s = b.clone();
                looks(&mut s, [401.7, floor + 1.62, 403.2], [400.0, floor + 1.0, 404.2]);
                save(&s.clear_frame(), [352, 60, 320, 460], folder, &format!("breaks_{k:02}"));
                // He stands still for the picture.
                b.fighters[1].lets_him_stand();
                b.act_unseen(&[StepInput::wait(3)]).unwrap();
            }
        }
        "kick" => {
            let armed = args.get(4).is_some_and(|v| v == "armed");
            let inside = args.get(5).is_some_and(|v| v == "inside");
            let (d, out) = b.a_door_to_kick(inside).expect("a door");
            let (at, way) = (b.door_at(d), out);
            let far = 1.35;
            b.set_down(at[0] + way.sin() * far, at[2] + way.cos() * far, way + std::f32::consts::PI);
            if inside { b.fighters[0].y = at[1]; }
            (b.fighters[0].armed, b.fighters[0].mag) = (armed, 30);
            b.third = false;
            b.fighters[0].pitch = args.get(6).and_then(|v| v.parse().ok()).unwrap_or(0.0);
            b.act_unseen(&[StepInput::wait(6), StepInput::hold(&["LeftShift", "f"], 1)]).unwrap();
            for k in 0..28 {
                let me = b.player().clone();
                let mid = [me.x - way.sin() * 0.45, me.y + 0.95, me.z - way.cos() * 0.45];
                for (name, turn, off) in [("side", way + 1.45, 2.5f32), ("aslant", way + 0.75, 2.7)] {
                    let mut s = b.clone();
                    s.fighters[1] = me.clone();
                    s.fighters[1].alive = true;
                    looks(&mut s, [mid[0] + turn.sin() * off, mid[1] + 0.3, mid[2] + turn.cos() * off], mid);
                    save(&s.clear_frame(), [262, 88, 500, 400], folder, &format!("kick_{name}_{k:02}"));
                }
                save(&b.clear_frame(), [152, 100, 720, 476], folder, &format!("kick_eye_{k:02}"));
                let mut s = b.clone();
                s.third = true;
                save(&s.clear_frame(), [152, 100, 720, 476], folder, &format!("kick_third_{k:02}"));
                println!("{k}: he is {:.2} m from the door, kicks {}, the leaf {:?}", (me.x - at[0]) * way.sin() + (me.z - at[2]) * way.cos(), me.is_kicking(), b.doors[d]);
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
            }
        }
        _ => {
            b.set_down(400.0, 400.0, 0.6);
            for (kind, level, part) in [(LootKind::Helmet, 3u8, 0.7f32), (LootKind::Vest, 2, 0.9)] {
                let kit = Kit::new(kind, level);
                b.fighters[0].puts(kind, Some(Kit { left: kit.left * part, ..kit }));
            }
            let me = &mut b.fighters[0];
            (me.armed, me.mag, me.spare, me.medkits, me.health) = (true, 24, 60, 2, 71.0);
            let p = [b.player().x + 0.4, b.player().y, b.player().z + 0.6];
            for (name, level) in [("better", 3u8), ("worse", 1)] {
                b.loot.clear();
                b.lays_kit(LootKind::Vest, Kit::new(LootKind::Vest, level), p);
                b.third = true;
                save(&b.frame(), [0, 0, 1024, 576], folder, &format!("signs_{name}"));
            }
        }
    }
}
