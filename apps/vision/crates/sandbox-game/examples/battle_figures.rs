//! Guns, things and people of our own island from near and far, to look at, the plainer way of drawing beside the detailed one: `battle_figures SEED FOLDER [WHAT]`
//! writes PPMs. WHAT is a part of a name: only pictures whose name has it are made. TIMES=1 says how long each picture takes.
//!
//! Every gun from its side at one metre and in hands at 1, 3, 8 and 20; every thing on the ground at 1.5 and 6 m; four people from before, the side, behind and
//! above, standing, crouched, lying and running; two sides with bands on their arms; under the sun, under clouds, in a room by lamp light, at night, through tubes.

use sandbox_game::battleground::kit::{Find, Lying, Parts, DOT, GRIP, HOLO, LAMP, LASER, MUZZLE, RAIL, SIGHT, SIX};
use sandbox_game::battleground::look::Style;
use sandbox_game::battleground::raid::{Lies, Mode};
use sandbox_game::battleground::wear::{Before, Item, EARS, EYES, NIGHT};
use sandbox_game::battleground::world::{Loot, LootKind};
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};

struct Studio {
    folder: String,
    wants: String,
    times: bool,
    seeds: [u64; 2],
}

impl Studio {
    fn save(&self, name: &str, b: &Battle) {
        if !name.contains(&self.wants) {
            return;
        }
        let f = b.frame();
        if self.times {
            let mut took: Vec<f32> = (0..9).map(|_| { let t = std::time::Instant::now(); let _ = b.frame(); t.elapsed().as_secs_f32() * 1000.0 }).collect();
            took.sort_by(f32::total_cmp);
            println!("{name}: {:.1} ms", took[2]);
        }
        std::fs::write(format!("{}/{name}.ppm", self.folder), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb].concat()).expect("the folder is there");
    }

    /// A flat place by these rules with nobody about but those who are put there.
    fn stage(&self, config: BattleConfig, overcast: bool) -> Battle {
        let mut b = Battle::new(self.seeds[usize::from(overcast)], BattleConfig { bots: 12, size_m: 400.0, ..config });
        b.sets_up(Vec::new());
        b.lying.clear();
        b.set_down(200.0, 200.0, 0.0);
        b.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
        b.config.like = false;
        b.third = false;
        b
    }
}

fn plain() -> BattleConfig {
    BattleConfig { graded: true, ..BattleConfig::official_close() }
}

/// The detailed picture as an eye sees it, without the camera on his chest.
fn detailed() -> BattleConfig {
    BattleConfig { body_camera: false, ..BattleConfig::field() }
}

fn puts(b: &mut Battle, who: usize, (right, ahead): (f32, f32), yaw: f32, stance: usize) {
    let (x, z) = (200.0 + right, 200.0 + ahead);
    let y = b.land.height(x, z);
    let f = &mut b.fighters[who];
    (f.x, f.y, f.z, f.yaw, f.pitch, f.stance, f.alive, f.health, f.fell) = (x, y, z, yaw, 0.0, stance, true, 100.0, None);
    (f.armed, f.mag, f.spare, f.moving, f.swims, f.stretched) = (true, 30, 90, false, false, stance == 2);
    f.raised = 0.0;
    f.legs = Default::default();
}

/// Looks from a height and with a tilt; `gone`: the one who looks holds nothing.
fn eye(b: &mut Battle, high: f32, pitch: f32) {
    let ground = b.land.height(200.0, 200.0);
    let f = &mut b.fighters[0];
    (f.y, f.pitch, f.armed) = (ground + high - 1.62, pitch, false);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let first = args[1].parse::<u64>().expect("a seed");
    // A day with sun and one without, as the seeds have them.
    let day = |grey: bool| (first..).find(|s| (Style::of(*s, false).skylight[0] > 0.40) == grey && Style::of(*s, false).sun[1] > 0.7).expect("there is one");
    let studio = Studio { folder: args[2].clone(), wants: args.get(3).cloned().unwrap_or_default(), times: std::env::var_os("TIMES").is_some(), seeds: [day(false), day(true)] };
    std::fs::create_dir_all(&studio.folder).expect("a folder");
    println!("sunny {}, overcast {}", studio.seeds[0], studio.seeds[1]);
    let pi = std::f32::consts::PI;
    if std::env::var_os("COST").is_some() {
        return costs(&studio);
    }
    for (how, config) in [("plain", plain()), ("detailed", detailed())] {
        let name = |what: &str| format!("{what}_{how}");
        // ---- Guns from their sides, bare above and with parts below.
        for gun in 0..4u8 {
            let mut b = studio.stage(config, false);
            // As from one metre: through the sights the picture is two and a half times as large.
            puts(&mut b, 1, (-0.25, 2.3), pi * 0.5, 0);
            let f = &mut b.fighters[1];
            (f.gun, f.raised) = (gun, 1.0);
            f.kit.parts = if std::env::var_os("BARE").is_some() { Parts::default() } else { Parts([[DOT, HOLO, SIX, 4][gun as usize], gun % 4, (gun + 1) % 4, 0, if gun % 2 == 0 { LAMP } else { LASER }]) };
            eye(&mut b, 1.55, 0.0);
            b.aiming = true;
            studio.save(&name(&format!("gun{gun}_side")), &b);
        }
        // ---- In hands, near and far.
        for far in [1.0f32, 3.0, 8.0, 20.0] {
            let mut b = studio.stage(config, false);
            for gun in 0..4usize {
                puts(&mut b, 1 + gun, ((gun as f32 - 1.5) * if far < 2.0 { 0.72 } else { 0.35 + far * 0.22 }, far + 0.3), pi * 0.5 + 0.5, 0);
                let f = &mut b.fighters[1 + gun];
                (f.gun, f.raised) = (gun as u8, 1.0);
                f.kit.parts = Parts::default().with(SIGHT, [0, DOT, HOLO, 0][gun]).with(RAIL, [LAMP, 0, LASER, 0][gun]).with(MUZZLE, [0, 1, 3, 2][gun]).with(GRIP, [1, 0, 2, 0][gun]);
            }
            eye(&mut b, 1.45, 0.0);
            studio.save(&name(&format!("hands_{far:02}m")), &b);
        }
        // ---- Standing about: from before, aslant, from the side and behind; with the rifle low, without one, crouched, and with it up.
        for (what, armed, stance, up) in [("ease", true, 0usize, 0.0f32), ("bare", false, 0, 0.0), ("crouched", true, 1, 0.0), ("crouchedbare", false, 1, 0.0), ("up", true, 0, 1.0), ("crouchedup", true, 1, 1.0)] {
            let mut b = studio.stage(config, false);
            for (k, turned) in [pi, pi * 0.75, pi * 0.5, 0.25].into_iter().enumerate() {
                puts(&mut b, 1 + k, ((k as f32 - 1.5) * 0.95, 2.5), turned, stance);
                let f = &mut b.fighters[1 + k];
                (f.armed, f.raised, f.gun) = (armed, up, [0, 1, 0, 1][k]);
            }
            eye(&mut b, if stance == 1 { 1.0 } else { 1.35 }, if stance == 1 { -0.12 } else { -0.16 });
            studio.save(&name(&format!("idle_{what}")), &b);
        }
        // Who has the lightest skin here, and who the darkest: twelve of them in a row, near.
        {
            let mut b = studio.stage(config, false);
            for k in 0..12usize {
                puts(&mut b, 1 + k, (((k % 6) as f32 - 2.5) * 0.52, 1.75 + 0.9 * (k / 6) as f32), pi + (k as f32 * 1.9).sin() * 0.5, 0);
                let f = &mut b.fighters[1 + k];
                (f.armed, f.helmet, f.vest) = (false, false, false);
                if k > 5 { f.y += 0.55; }
            }
            eye(&mut b, 1.75, -0.03);
            studio.save(&name("idle_skins"), &b);
        }
        // ---- Things.
        for (place, far) in [("near", 1.5f32), ("far", 6.0)] {
            let mut b = studio.stage(config, false);
            for (k, kind) in LootKind::ALL.into_iter().chain([LootKind::Scope]).enumerate() {
                let (x, z) = (200.0 + ((k % 5) as f32 - 2.0) * 0.52 * (far / 1.5).powf(0.6), 200.0 + far - 0.3 + 0.55 * (k / 5) as f32 * (far / 1.5).powf(0.8));
                b.loot.push(Loot { kind, x, y: b.land.height(x, z), z, taken: false, gun: 1 });
            }
            eye(&mut b, 1.5, -(1.45f32 / (far + 0.1)).atan());
            studio.save(&name(&format!("things_{place}")), &b);
            b.loot.clear();
            let wear = |p: usize, k: u8| Find::Wear(Item::new(p, k));
            let finds = [wear(EYES, 1), wear(EARS, 1), wear(EARS, 2), wear(EARS, 3), wear(NIGHT, 1), wear(NIGHT, 3), wear(NIGHT, 4), wear(NIGHT, 5), Find::Drone { camera: 3, left: 100 }, Find::Wire, Find::Part { slot: 0, kind: 1 }, Find::Part { slot: 0, kind: 6 }, Find::Part { slot: 1, kind: 3 }, Find::Part { slot: 3, kind: 1 }, Find::Part { slot: 4, kind: 1 }];
            for (k, what) in finds.into_iter().enumerate() {
                let (x, z) = (200.0 + ((k % 5) as f32 - 2.0) * 0.52 * (far / 1.5).powf(0.6), 200.0 + far - 0.4 + 0.42 * (k / 5) as f32 * (far / 1.5).powf(0.8));
                b.lying.push(Lying { at: [x, b.land.height(x, z), z], what, taken: false });
            }
            studio.save(&name(&format!("finds_{place}")), &b);
        }
        for (part, from) in [("one", 0u8), ("two", 15)] {
            let mut b = Battle::new(studio.seeds[0], BattleConfig { mode: Mode::Raid, size_m: 400.0, ..config });
            b.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
            // Where the way before him is free.
            let (x, y, z) = (b.fighters[0].x, b.fighters[0].y, b.fighters[0].z);
            let way = (0..32).map(|k| k as f32 * 0.196).max_by(|a, c| { let free = |a: f32| b.first_solid([x, y + 0.5, z], [a.sin(), 0.0, a.cos()], 6.0); free(*a).total_cmp(&free(*c)) }).expect("a way");
            b.third = false;
            let raid = b.raid.as_mut().expect("a raid");
            raid.lying.clear();
            for k in 0..15u8 {
                let ware = if from == 0 { k } else { [15, 16, 17, 18, 19, 20, 23, 24, 25, 53, 54, 55, 56, 58, 61][k as usize] };
                let (right, ahead) = ((f32::from(k % 5) - 2.0) * 0.55, 1.3 + 0.5 * f32::from(k / 5));
                raid.lying.push(Lies { ware, at: [x + way.cos() * right + way.sin() * ahead, y, z - way.sin() * right + way.cos() * ahead], found: true, left: 100, taken: false });
            }
            let me = &mut b.fighters[0];
            (me.yaw, me.pitch, me.armed) = (way, -0.72, false);
            studio.save(&name(&format!("wares_{part}")), &b);
        }
        // ---- People.
        for (stance, word) in ["standing", "crouched", "lying"].into_iter().enumerate() {
            for (light, grey) in [("sunny", false), ("overcast", true)] {
                let mut b = studio.stage(config, grey);
                for k in 0..4usize {
                    puts(&mut b, 1 + k, ((k as f32 - 1.5) * if stance == 2 { 1.15 } else { 0.95 }, 2.7), [pi, pi * 0.5, 0.0, pi * 1.25][k], stance);
                    let f = &mut b.fighters[1 + k];
                    (f.gun, f.vest, f.helmet, f.worn.helmet, f.worn.vest) = (k as u8, k != 3, k < 2, [2, 3, 0, 0][k], [2, 3, 1, 0][k]);
                    (f.vest_left, f.helmet_left, f.worn.visor) = (200.0, 140.0, 0.0);
                }
                eye(&mut b, [1.35, 1.1, 0.9][stance], [-0.16, -0.16, -0.22][stance]);
                studio.save(&name(&format!("people_{word}_{light}")), &b);
            }
        }
        let mut b = studio.stage(config, false);
        for k in 0..4usize {
            // One who has truly run so many steps, set down there as he is just then.
            let mut runs = studio.stage(config, false);
            let way = [pi * 0.5, pi * 0.5, pi * 0.85, 0.3][k];
            runs.set_down(200.0 - 1.0 + k as f32 * 0.7, 190.0, way);
            puts(&mut runs, 5, (60.0, 60.0), 0.0, 0);
            (runs.fighters[0].armed, runs.fighters[0].helmet, runs.fighters[0].vest) = (true, k % 2 == 0, k % 2 == 1);
            let keys: &[&str] = if k < 3 { &["w", "LeftShift"] } else { &["w"] };
            runs.act(&[StepInput::hold(keys, 22 + 4 * k as u32)]).expect("lawful");
            let (mut him, x, z) = (runs.fighters[0].clone(), 200.0 + (k as f32 - 1.5) * 1.1, 203.2);
            for at in &mut him.legs.at {
                *at = [at[0] - him.x + x, at[1] - him.z + z];
            }
            (him.x, him.z) = (x, z);
            b.fighters[1 + k] = him;
        }
        eye(&mut b, 1.35, -0.14);
        studio.save(&name("people_running"), &b);
        // From above, as a drone has them, and who fell.
        let mut b = studio.stage(config, false);
        for k in 0..6usize {
            puts(&mut b, 1 + k, ((k % 3) as f32 * 1.5 - 1.5, 2.2 + 1.5 * (k / 3) as f32), k as f32 * 1.1, k % 3);
            let f = &mut b.fighters[1 + k];
            (f.helmet, f.vest, f.side) = (k % 2 == 0, k % 2 == 1, 1 + (k % 2) as u8);
        }
        eye(&mut b, 5.5, -1.05);
        studio.save(&name("people_from_above"), &b);
        for k in 0..4usize {
            b.fells(1 + k);
        }
        eye(&mut b, 2.2, -0.75);
        studio.save(&name("fallen"), &b);
        // Faces and sights before them.
        let mut b = studio.stage(config, false);
        for k in 0..4usize {
            puts(&mut b, 1 + k, ((k as f32 - 1.5) * 0.55, 1.25), pi + 0.35 * (k as f32 - 1.5), 0);
            let f = &mut b.fighters[1 + k];
            (f.armed, f.helmet, f.worn.helmet, f.helmet_left) = (false, k % 2 == 0, [1, 0, 2, 0][k], 120.0);
            f.kit.gear.has = [1, 3, 3];
            f.kit.gear.before = [Before::Nothing, Before::Shades, Before::Night, Before::Nothing][k];
        }
        eye(&mut b, 1.6, 0.0);
        studio.save(&name("heads"), &b);
        // ---- Two sides, near and at 8, 15 and 25 m.
        for (light, grey) in [("sunny", false), ("overcast", true)] {
            let mut b = studio.stage(config, grey);
            for k in 0..8usize {
                let far = [3.5f32, 8.0, 15.0, 25.0][k / 2];
                puts(&mut b, 1 + k, ((k as f32 - 3.5) * far * 0.16, far), 1.0 + k as f32 * 2.1, 0);
                let f = &mut b.fighters[1 + k];
                (f.side, f.helmet, f.vest) = (1 + (k % 2) as u8, k % 3 == 0, k % 3 == 1);
            }
            eye(&mut b, 1.6, -0.03);
            studio.save(&name(&format!("sides_{light}")), &b);
        }
        // ---- At night by his own lamp, and through tubes; the camera on his chest by day.
        for (word, dark, tube) in [("lamp", 1.0, 0u8), ("green_tube", 1.0, 2), ("warmth", 1.0, 5)] {
            let mut b = studio.stage(BattleConfig { dark, ..config }, false);
            for k in 0..4usize {
                let far = [3.5f32, 6.0, 10.0, 15.0][k];
                puts(&mut b, 1 + k, ((k as f32 - 1.5) * far * 0.22, far), 2.0 + k as f32 * 1.3, 0);
                (b.fighters[1 + k].side, b.fighters[1 + k].helmet) = (1 + (k % 2) as u8, k % 2 == 0);
            }
            let me = &mut b.fighters[0];
            (me.armed, me.mag) = (true, 30);
            me.kit.parts = Parts::default().with(RAIL, LAMP);
            me.kit.lamp_on = tube == 0;
            if tube > 0 {
                (me.helmet, me.worn.helmet, me.helmet_left) = (true, 2, 150.0);
                me.kit.gear.has[NIGHT] = tube;
                (me.kit.gear.charge, me.kit.gear.before) = (90_000, Before::Night);
            }
            studio.save(&name(&format!("night_{word}")), &b);
        }
        for (word, grey, far) in [("sunny", false, 1.0f32), ("overcast", true, 1.0)] {
            let mut b = studio.stage(BattleConfig { body_camera: true, ..config }, grey);
            for k in 0..8usize {
                puts(&mut b, 1 + k, ((k as f32 - 3.5) * (1.1 + 0.25 * (k % 3) as f32), (3.0 + 1.4 * (k % 4) as f32) * far), 0.6 + k as f32 * 1.7, 0);
                let f = &mut b.fighters[1 + k];
                (f.side, f.helmet, f.vest, f.gun) = (1 + (k % 2) as u8, k % 3 == 0, k % 3 == 1, (k % 4) as u8);
            }
            let me = &mut b.fighters[0];
            (me.armed, me.mag, me.spare, me.gun) = (true, 30, 90, if grey { 1 } else { 0 });
            me.kit.parts = Parts::default().with(SIGHT, if grey { 0 } else { DOT }).with(RAIL, LAMP).with(GRIP, 1);
            b.act(&[StepInput { buttons: vec!["1".into()], ..StepInput::wait(14) }]).expect("lawful");
            for k in 0..8usize {
                b.fighters[1 + k].alive = true;
                puts(&mut b, 1 + k, ((k as f32 - 3.5) * (1.1 + 0.25 * (k % 3) as f32), 3.0 + 1.4 * (k % 4) as f32), 0.6 + k as f32 * 1.7, 0);
            }
            studio.save(&name(&format!("chest_{word}")), &b);
        }
    }
}

/// Eight people within fifteen metres, drawn plainly and in detail by turns, so that whatever else the computer does falls on both: the quickest and the middle.
fn costs(studio: &Studio) {
    for (word, chest) in [("as the eye has it", false), ("camera on his chest", true)] {
        let scene = |fine: bool| {
            let mut b = studio.stage(BattleConfig { body_camera: chest, detailed: fine, faces_blurred: fine, armbands: fine, ..BattleConfig::field() }, false);
            for k in 0..8usize {
                puts(&mut b, 1 + k, ((k as f32 - 3.5) * 1.15, 2.5 + 1.75 * ((k * 3) % 8) as f32), 0.6 + k as f32 * 1.7, k % 2);
                let f = &mut b.fighters[1 + k];
                (f.side, f.helmet, f.vest, f.gun) = (1 + (k % 2) as u8, k % 3 == 0, k % 2 == 1, (k % 4) as u8);
            }
            b.fighters[0].armed = true;
            b
        };
        let both = [scene(false), scene(true)];
        let mut took = [Vec::new(), Vec::new()];
        for _ in 0..60 {
            for (b, took) in both.iter().zip(&mut took) {
                let t = std::time::Instant::now();
                let _ = b.clear_frame();
                took.push(t.elapsed().as_secs_f32() * 1000.0);
            }
        }
        took.iter_mut().for_each(|t| t.sort_by(f32::total_cmp));
        println!("{word}: plain {:.1} ms (middle {:.1}), detailed {:.1} ms (middle {:.1})", took[0][0], took[0][30], took[1][0], took[1][30]);
    }
}
