//! What the camera on the player's chest films: `battle_bodycam SEED FOLDER [NAMES]` writes one picture a scene and says beside the numbers measured on public
//! footage how light, how pale and how round each is; `battle_bodycam time SEED LOOKS` sets the time of a picture through the lens beside that without.

use std::io::Write;

use sandbox_game::battleground::kit::Parts;
use sandbox_game::battleground::wear::{Before, EYES, NIGHT};
use sandbox_game::battleground::night_sights::{lasts, GREEN};
use sandbox_game::battleground::{bodycam, Battle, BattleConfig, StepInput};
use sandbox_game::render::GameFrame;

type Any = Box<dyn std::error::Error>;

fn island(seed: u64, dark: f32) -> Battle {
    let mut g = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 3, like: false, dark, drones: false, ..BattleConfig::field() });
    g.config.like = true;
    away(&mut g);
    let me = &mut g.fighters[0];
    (me.armed, me.mag, me.spare, me.kit.parts) = (true, 30, 90, Parts([1, 1, 1, 0, 1]));
    g
}

fn away(g: &mut Battle) {
    g.fighters.iter_mut().skip(1).for_each(|f| (f.x, f.z, f.health, f.armed, f.mag) = (5.0, 5.0, 100.0, false, 0));
}

/// Somebody so far before the camera and so much to its right, turned this way.
fn put(g: &mut Battle, i: usize, far: f32, aside: f32, turned: f32) {
    let me = g.player().clone();
    let way = me.yaw + aside;
    let (x, z) = (me.x + way.sin() * far, me.z + way.cos() * far);
    let y = if g.room_of([me.x, me.y + 1.0, me.z]).is_some() { me.y } else { g.land.surface(x, z) };
    g.lets_go(i);
    let f = &mut g.fighters[i];
    (f.x, f.y, f.z, f.yaw, f.pitch, f.armed, f.mag, f.raised, f.stance) = (x, y, z, way + turned, 0.0, true, 30, 1.0, 0);
    (f.legs, f.moving, f.swims) = (Default::default(), false, false);
}

/// The others are out of the way meanwhile: nobody shoots at who poses.
fn does(g: &mut Battle, keys: &[&str], buttons: &[&str], dx: i32, steps: u32) -> Result<(), String> {
    away(g);
    let act = StepInput { buttons: buttons.iter().map(|b| b.to_string()).collect(), dx, ..StepInput::hold(keys, steps) };
    g.act_unseen(&[act]).map(|_| ())
}

/// A place before a village that is open for so many metres.
fn before_a_village(g: &Battle, times: f32, nth: usize) -> Option<([f32; 3], f32)> {
    let v = g.land.villages[0];
    let open = |p: &(f32, f32)| {
        let way = (v.x - p.0).atan2(v.z - p.1);
        g.free(p.0, p.1) && g.land.height(p.0, p.1) > 1.0 && (1..14).all(|m| g.free(p.0 + way.sin() * m as f32, p.1 + way.cos() * m as f32))
    };
    let p = (0..900).map(|k| (v.x + v.r * times * (k as f32 * 0.7).sin(), v.z + v.r * times * (k as f32 * 0.7).cos())).filter(open).nth(nth)?;
    Some(([p.0, g.land.height(p.0, p.1), p.1], (v.x - p.0).atan2(v.z - p.1)))
}

/// A house of one storey, with windows or without: its first door, the way in, and its middle.
fn house(g: &Battle, shut: bool, nth: usize) -> Option<([f32; 3], f32, [f32; 3])> {
    let all = g.houses.iter().filter(|h| h.storeys == 1 && h.openings.iter().any(|o| o.window) != shut);
    let h = all.filter(|h| h.openings.iter().any(|o| !o.window)).nth(nth)?;
    let o = h.openings.iter().find(|o| !o.window)?;
    let middle = [(h.lo[0] + h.hi[0]) / 2.0, h.floor, (h.lo[1] + h.hi[1]) / 2.0];
    Some((o.at, (middle[0] - o.at[0]).atan2(middle[2] - o.at[2]), middle))
}

fn look(g: &mut Battle, at: [f32; 3], yaw: f32) -> Result<(), String> {
    g.set_down(at[0], at[2], yaw);
    g.fighters[0].y = at[1];
    // Till the camera hangs still and has got used to the light.
    does(g, &[], &[], 0, 45)?;
    away(g);
    Ok(())
}

/// What is measured of a picture: the parts of its light, mean colour, how full, the middle and the corners.
struct Seen {
    light: [f32; 5],
    mean: [f32; 3],
    full: f32,
    middle: f32,
    corner: f32,
    ground: f32,
}

fn seen(f: &GameFrame) -> Seen {
    let (w, h) = (f.width as usize, f.height as usize);
    let light = |i: usize| f32::from(f.rgb[i * 3]) * 0.299 + f32::from(f.rgb[i * 3 + 1]) * 0.587 + f32::from(f.rgb[i * 3 + 2]) * 0.114;
    let mut all: Vec<f32> = (0..w * h).map(light).collect();
    let over = |x: std::ops::Range<usize>, y: std::ops::Range<usize>| { let n = (x.len() * y.len()) as f32; y.flat_map(|b| x.clone().map(move |a| b * w + a)).map(light).sum::<f32>() / n };
    let middle = over(w * 2 / 5..w * 3 / 5, h * 2 / 5..h * 3 / 5);
    let c = 40;
    // The two on the left: on the right stand signs.
    let corner = [(0, 0), (0, h - c)].iter().map(|(a, b)| over(*a..a + c, *b..b + c)).sum::<f32>() / 2.0;
    let mean = [0, 1, 2].map(|k| f.rgb.iter().skip(k).step_by(3).map(|v| f32::from(*v)).sum::<f32>() / (w * h) as f32);
    let full = f.rgb.chunks_exact(3).map(|p| { let (a, b) = (p.iter().max().map_or(0, |v| *v), p.iter().min().map_or(0, |v| *v)); f32::from(a - b) / f32::from(a.max(1)) }).sum::<f32>() / (w * h) as f32;
    // How full the colours are on the ground alone, without what is written there.
    let low: Vec<usize> = (300 * w..480 * w).filter(|i| i % w < 840).collect();
    let ground = low.iter().map(|i| { let p = &f.rgb[i * 3..i * 3 + 3]; let (a, b) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2])); f32::from(a - b) / f32::from(a.max(1)) }).sum::<f32>() / low.len() as f32;
    all.sort_by(f32::total_cmp);
    Seen { ground, light: [0.05, 0.25, 0.5, 0.75, 0.95].map(|p| all[((all.len() - 1) as f32 * p) as usize]), mean, full, middle, corner }
}

/// Measured on footage: what kind of place, and the numbers in words.
const FOOTAGE: [(&str, &str); 6] = [
    ("yard", "16/39/65/113/249  rgb 85/91/96   full .06-.20"),
    ("street", "7/47/95/130/166   rgb 75/83/92   full .06-.20"),
    ("house", "1/5/20/51/92                     full .06-.20"),
    ("black", "1/3/6/12/22       rgb 18/19/21   full .06-.20"),
    ("lamp", "1/6/12/24/87      rgb 26/25/22   middle 84 corner 3"),
    ("green", "60/87/114/139/174 rgb 80/134/86  middle 146-164 corner 69-78"),
];

struct Shoot {
    folder: std::path::PathBuf,
    names: Option<String>,
    raw: bool,
}

impl Shoot {
    fn wants(&self, name: &str) -> bool {
        self.names.as_ref().is_none_or(|n| n.split(',').any(|n| name.starts_with(n)))
    }

    fn save(&self, name: &str, f: &GameFrame) -> std::io::Result<()> {
        let mut out = std::fs::File::create(self.folder.join(format!("{name}.ppm")))?;
        write!(out, "P6\n{} {}\n255\n", f.width, f.height)?;
        out.write_all(&f.rgb)
    }

    fn takes(&self, name: &str, like: &str, g: &Battle) -> Result<(), Any> {
        let f = g.frame();
        self.save(name, &f)?;
        if let Some(raw) = bodycam::before_the_film(g).filter(|_| self.raw) {
            self.save(&format!("{name}_raw"), &raw)?;
        }
        let s = seen(&f);
        let said = FOOTAGE.iter().find(|m| m.0 == like).map_or("", |m| m.1);
        println!("{name:<16} {}  rgb {}  full {:.2} ({:.2} low)  middle {:.0} corner {:.0}   | {like}: {said}", s.light.map(|v| format!("{v:.0}")).join("/"), s.mean.map(|v| format!("{v:.0}")).join("/"), s.full, s.ground, s.middle, s.corner);
        Ok(())
    }
}

fn main() -> Result<(), Any> {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "time" {
        return time(args[2].parse()?, args[3].parse()?);
    }
    let (seed, folder) = (args[1].parse::<u64>()?, std::path::PathBuf::from(&args[2]));
    std::fs::create_dir_all(&folder)?;
    let shoot = Shoot { folder, names: args.get(3).cloned(), raw: std::env::var("RAW").is_ok() };
    if shoot.wants("day") {
        let base = island(seed, 0.0);
        let (at, yaw) = before_a_village(&base, 1.15, 0).ok_or("no place")?;
        let mut g = base.clone();
        look(&mut g, at, yaw)?;
        put(&mut g, 1, 15.0, -0.33, 2.9);
        put(&mut g, 2, 30.0, 0.18, 3.3);
        put(&mut g, 3, 6.0, -0.55, 2.2);
        shoot.takes("day_stands", "yard", &g)?;
        let mut before = g.clone();
        before.config.body_camera = false;
        before.third = false;
        shoot.save("day_before", &before.frame())?;
        shoot.save("day_straight", &bodycam::Lens::WORN.straightened(&g.frame(), g.worn_camera().map_or(0.0, |p| p.roll)))?;
        let mut a = g.clone();
        does(&mut a, &["w"], &[], 0, 17)?;
        put(&mut a, 1, 6.0, -0.15, 3.0);
        put(&mut a, 2, 15.0, 0.2, 2.0);
        shoot.takes("day_walks", "yard", &a)?;
        let mut a = g.clone();
        does(&mut a, &["w", "LeftShift"], &[], 0, 26)?;
        does(&mut a, &["w", "LeftShift"], &[], 110, 9)?;
        shoot.takes("day_sprints_turn", "yard", &a)?;
        let mut a = g.clone();
        does(&mut a, &[], &["1"], 0, 24)?;
        put(&mut a, 1, 15.0, 0.0, 3.1);
        put(&mut a, 2, 30.0, -0.09, 3.3);
        put(&mut a, 3, 6.0, -0.35, 2.0);
        shoot.takes("day_shouldered", "yard", &a)?;
        let mut a = g.clone();
        does(&mut a, &[], &["1"], 0, 24)?;
        does(&mut a, &[], &["1", "0"], 0, 6)?;
        put(&mut a, 1, 15.0, 0.0, 3.1);
        shoot.takes("day_fires", "yard", &a)?;
        let mut a = g.clone();
        a.fighters[0].mag = 3;
        does(&mut a, &["r"], &[], 0, 1)?;
        does(&mut a, &[], &[], 0, 16)?;
        shoot.takes("day_loads_first", "yard", &a)?;
        does(&mut a, &[], &[], 0, 12)?;
        shoot.takes("day_loads", "yard", &a)?;
        let mut a = g.clone();
        does(&mut a, &[], &[], 90, 5)?;
        shoot.takes("day_turns", "yard", &a)?;
        let mut a = g.clone();
        does(&mut a, &["z"], &[], 0, 1)?;
        does(&mut a, &[], &[], 0, 30)?;
        shoot.takes("day_lies", "yard", &a)?;
        let mut a = g.clone();
        a.fighters[0].pitch = -0.7;
        does(&mut a, &[], &[], 0, 20)?;
        shoot.takes("day_looks_down", "yard", &a)?;
    }
    if shoot.wants("air") {
        // From the plane to the ground, by nobody's eye but his own.
        let mut g = Battle::new(seed, BattleConfig { bots: 3, ..BattleConfig::field() });
        does(&mut g, &["w"], &[], 0, 70)?;
        shoot.takes("air_plane", "yard", &g)?;
        does(&mut g, &["f"], &[], 0, 1)?;
        does(&mut g, &["w"], &[], 0, 90)?;
        g.fighters[0].pitch = -0.5;
        shoot.takes("air_falls", "yard", &g)?;
        for _ in 0..60 {
            if g.aloft().is_some_and(|m| m > 90.0) {
                does(&mut g, &["w"], &[], 0, 30)?;
            }
        }
        g.fighters[0].pitch = -0.2;
        shoot.takes("air_canopy", "yard", &g)?;
    }
    if shoot.wants("star") {
        let base = island(seed, 1.0);
        let (at, yaw) = before_a_village(&base, 1.15, 0).ok_or("no place")?;
        for (name, far, many) in [("star_one_9", 9.0, 1), ("star_one_22", 22.0, 1), ("star_one_45", 45.0, 1), ("star_three_9", 9.0, 3)] {
            let mut g = base.clone();
            // Where nothing stands between.
            let clear = |w: f32| { let (x, z) = (at[0] + w.sin() * far, at[2] + w.cos() * far); g.free(x, z) && g.land.height(x, z) > 0.5 && !g.blocked([at[0], at[1] + 1.5, at[2]], [x, g.land.surface(x, z) + 1.3, z]) };
            let yaw = (0..60).map(|k| yaw + 0.105 * k as f32).find(|w| clear(w - 0.12)).unwrap_or(yaw);
            look(&mut g, at, yaw)?;
            for i in 1..=many {
                put(&mut g, i, far, -0.16 + 0.16 * i as f32 - if many == 1 { 0.12 } else { 0.0 }, 0.0);
                let (me, eye) = ((g.player().x, g.player().z), g.player().eye());
                let f = &mut g.fighters[i];
                (f.yaw, f.pitch, f.kit.parts, f.kit.lamp_on) = ((me.0 - f.x).atan2(me.1 - f.z), ((eye[1] - f.y - 1.5) / far).atan(), Parts([1, 0, 0, 0, 1]), true);
            }
            g.blinds_for(12);
            shoot.takes(name, "lamp", &g)?;
            g.config.body_camera = false;
            shoot.save(&format!("{name}_eye"), &g.frame())?;
        }
    }
    if shoot.wants("door") {
        let mut g = island(seed, 0.0);
        let (door, yaw, middle) = house(&g, false, 1).ok_or("no house")?;
        let (x, z) = (door[0] - 5.0 * yaw.sin(), door[2] - 5.0 * yaw.cos());
        let at = [x, g.land.surface(x, z), z];
        look(&mut g, at, yaw)?;
        shoot.takes("door_before", "street", &g)?;
        look(&mut g, [middle[0] - 1.5 * yaw.sin(), middle[1], middle[2] - 1.5 * yaw.cos()], yaw + 0.4)?;
        shoot.takes("door_inside", "house", &g)?;
        look(&mut g, [middle[0] + 1.5 * yaw.sin(), middle[1], middle[2] + 1.5 * yaw.cos()], yaw + 3.6)?;
        shoot.takes("door_inside_back", "house", &g)?;
        // Out of the dark into the day, before the camera has followed.
        g.set_down(door[0] - 2.0 * yaw.sin(), door[2] - 2.0 * yaw.cos(), yaw + 3.1);
        does(&mut g, &[], &[], 0, 3)?;
        shoot.takes("door_out", "street", &g)?;
    }
    if shoot.wants("dim") {
        let mut g = island(seed, 0.0);
        let (_, yaw, middle) = house(&g, true, 1).ok_or("no house")?;
        look(&mut g, [middle[0] - 2.0 * yaw.sin(), middle[1], middle[2] - 2.0 * yaw.cos()], yaw + 0.3)?;
        put(&mut g, 1, 3.5, 0.25, 2.8);
        shoot.takes("dim_room", "black", &g)?;
        let mut eye = g.clone();
        eye.config.body_camera = false;
        shoot.save("dim_room_eye", &eye.frame())?;
        g.fighters[0].kit.lamp_on = true;
        shoot.takes("dim_room_lamp", "lamp", &g)?;
        does(&mut g, &[], &["1"], 0, 20)?;
        away(&mut g);
        put(&mut g, 1, 3.5, 0.0, 2.8);
        shoot.takes("dim_room_aims", "lamp", &g)?;
    }
    if shoot.wants("night") {
        let mut g = island(seed, 1.0);
        let (at, yaw) = before_a_village(&g, 1.15, 0).ok_or("no place")?;
        look(&mut g, at, yaw)?;
        put(&mut g, 1, 6.0, 0.18, 2.9);
        put(&mut g, 2, 15.0, -0.08, 3.2);
        shoot.takes("night_dark", "black", &g)?;
        let mut a = g.clone();
        a.fighters[0].kit.lamp_on = true;
        does(&mut a, &[], &["1"], 0, 16)?;
        put(&mut a, 1, 6.0, 0.10, 2.9);
        put(&mut a, 2, 15.0, -0.08, 3.2);
        shoot.takes("night_lamp", "lamp", &a)?;
        let gear = &mut g.fighters[0].kit.gear;
        (gear.has[EYES], gear.has[NIGHT], gear.charge, gear.before) = (0, GREEN, lasts(GREEN), Before::Night);
        shoot.takes("night_green", "green", &g)?;
        let (_, yaw, middle) = house(&g, false, 1).ok_or("no house")?;
        let mut a = g.clone();
        a.fighters[0].kit.gear.before = Before::Nothing;
        look(&mut a, [middle[0] - 2.0 * yaw.sin(), middle[1], middle[2] - 2.0 * yaw.cos()], yaw + 0.3)?;
        a.fighters[0].kit.lamp_on = true;
        shoot.takes("night_room_lamp", "lamp", &a)?;
    }
    Ok(())
}

/// The least of four times from the same place, one after the other, so that whatever else runs meets both alike.
fn time(first: u64, looks: u64) -> Result<(), Any> {
    for (name, dark) in [("day", 0.0), ("night, lamp on", 1.0)] {
        let mut took = [Vec::new(), Vec::new()];
        for look in 0..looks {
            let mut g = island(first + look / 6, dark);
            let v = g.land.villages[look as usize % g.land.villages.len()];
            let a = look as f32 * 2.4;
            g.set_down(v.x + v.r * 0.6 * a.sin(), v.z + v.r * 0.6 * a.cos(), a * 1.7);
            g.fighters[0].kit.lamp_on = dark > 0.0;
            let mut old = g.clone();
            (old.config.body_camera, old.third) = (false, false);
            let _ = (g.frame(), old.frame());
            let mut best = [f32::INFINITY; 2];
            for _ in 0..4 {
                for (k, b) in [&g, &old].into_iter().enumerate() {
                    let at = std::time::Instant::now();
                    std::hint::black_box(b.frame());
                    best[k] = best[k].min(at.elapsed().as_secs_f32() * 1000.0);
                }
            }
            (0..2).for_each(|k| took[k].push(best[k]));
        }
        let middle = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); v[v.len() / 2] };
        let [mut with, mut without] = took;
        let (a, b) = (middle(&mut with), middle(&mut without));
        println!("{name}: {a:.1} ms through the lens, {b:.1} ms without, {:.1} more", a - b);
    }
    Ok(())
}
