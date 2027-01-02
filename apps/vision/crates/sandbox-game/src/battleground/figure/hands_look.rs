//! Pictures of hands and guns for whoever judges them by eye. Ignored: `HANDS=folder cargo test hands_look -- --ignored`.

use rayon::prelude::*;

use super::super::world::Fighter;
use super::super::{Battle, BattleConfig};
use super::people::{somebody, Doing};
use super::reloads::{Act, Handled, SHOWN};
use super::solid::{add, cross, dot, len, mul, sub, unit, Solid, V};

const SIDE: usize = 360;

fn folder() -> String {
    let f = std::env::var("HANDS").unwrap_or_else(|_| "C:/Users/lp/bench/nn/maps/hands".into());
    std::fs::create_dir_all(&f).expect("a folder for the pictures");
    f
}

pub(super) fn save(name: &str, w: usize, h: usize, rgb: &[u8]) {
    std::fs::write(format!("{}/{name}.ppm", folder()), [format!("P6 {w} {h} 255\n").into_bytes(), rgb.to_vec()].concat()).expect("the picture is written");
}

/// The solids seen from far off: `from` degrees round him (0 from before him, 90 from his right), `high` degrees from above; `mid` in the middle, `wide` metres.
pub(super) fn view(all: &[Solid], from: f32, high: f32, mid: V, wide: f32, px: usize) -> Vec<u8> {
    let (a, e) = (from.to_radians(), high.to_radians());
    let out: V = [a.sin() * e.cos(), e.sin(), a.cos() * e.cos()];
    let d = mul(out, -1.0);
    let right = unit(cross(d, [0.0, 1.0, 0.0]));
    let up = cross(right, d);
    let right = if dot(right, [-a.cos(), 0.0, a.sin()]) < 0.0 { mul(right, -1.0) } else { right };
    let up = if up[1] < 0.0 { mul(up, -1.0) } else { up };
    let sun = unit(add(out, add(mul(up, 0.8), mul(right, -0.5))));
    let mut rgb = vec![0u8; px * px * 3];
    rgb.par_chunks_mut(px * 3).enumerate().for_each(|(row, line)| {
        for (col, p) in line.chunks_mut(3).enumerate() {
            let (u, v) = (((col as f32 + 0.5) / px as f32 - 0.5) * wide, (0.5 - (row as f32 + 0.5) / px as f32) * wide);
            let o = add(add(add(mid, mul(right, u)), mul(up, v)), mul(out, 4.0));
            let mut best: Option<(f32, usize, super::solid::Hit)> = None;
            for (k, s) in all.iter().enumerate() {
                if s.may_meet(o, d) {
                    if let Some(h) = s.meets_before(o, d, best.as_ref().map_or(f32::INFINITY, |b| b.0)) {
                        best = Some((h.t, k, h));
                    }
                }
            }
            let c = match best {
                Some((_, k, h)) => {
                    let n = all[k].normal(&h);
                    let light = 0.45 + 0.65 * dot(n, sun).max(0.0) + 0.1 * n[1].max(0.0);
                    all[k].paint.c.map(|v| (v * light + 14.0).min(255.0) as u8)
                }
                None => {
                    // A line at every quarter of a metre of height, so that sizes can be read.
                    let y = o[1] + d[1] * 4.0;
                    if (y * 4.0 - (y * 4.0).round()).abs() < wide / px as f32 * 2.0 { [176, 178, 182] } else { [206, 208, 212] }
                }
            };
            p.copy_from_slice(&c);
        }
    });
    rgb
}

/// Pictures beside one another.
pub(super) fn sheet(name: &str, px: usize, rows: &[Vec<Vec<u8>>]) {
    let across = rows.iter().map(Vec::len).max().unwrap_or(0);
    let (w, h) = (across * px, rows.len() * px);
    let mut all = vec![255u8; w * h * 3];
    for (r, row) in rows.iter().enumerate() {
        for (c, one) in row.iter().enumerate() {
            for y in 0..px {
                let at = ((r * px + y) * w + c * px) * 3;
                all[at..at + (px - 2) * 3].copy_from_slice(&one[y * px * 3..(y * px + px - 2) * 3]);
            }
        }
    }
    save(name, w, h, &all);
}

/// A bare field with the player on it, detailed and with the camera on his chest.
pub(super) fn plain(gun: u8) -> Battle {
    let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, like: false, two_guns: true, parts: true, ..BattleConfig::field() });
    (b.config.like, b.goes_on, b.green) = (false, true, None);
    b.clear_field();
    b.loot.clear();
    b.lying.clear();
    for (i, z, yaw) in [(0, 100.0, 0.0), (1, 140.0, std::f32::consts::PI)] {
        b.stand(i, (200.0, z), 0);
        let f = &mut b.fighters[i];
        (f.armed, f.mag, f.spare, f.gun, f.yaw, f.pitch) = (true, 30, 90, gun, yaw, 0.0);
        f.stays_put();
    }
    b.fighters[1].alive = false;
    (b.air, b.third) = (None, false);
    b
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Way {
    pub name: &'static str,
    pub stance: usize,
    pub raised: f32,
    pub runs: bool,
    pub lean: f32,
}

pub(super) const WAYS: [Way; 7] = [
    Way { name: "ease", stance: 0, raised: 0.0, runs: false, lean: 0.0 },
    Way { name: "aim", stance: 0, raised: 1.0, runs: false, lean: 0.0 },
    Way { name: "run", stance: 0, raised: 0.0, runs: true, lean: 0.0 },
    Way { name: "lean", stance: 0, raised: 1.0, runs: false, lean: 1.0 },
    Way { name: "crouch", stance: 1, raised: 0.0, runs: false, lean: 0.0 },
    Way { name: "crouchaim", stance: 1, raised: 1.0, runs: false, lean: 0.0 },
    Way { name: "lie", stance: 2, raised: 0.0, runs: false, lean: 0.0 },
];

pub(super) fn one(b: &Battle, gun: u8, way: Way) -> Fighter {
    let mut f = b.fighters[0].clone();
    (f.x, f.y, f.z, f.yaw, f.pitch, f.gun, f.stance, f.alive, f.swims, f.armed) = (0.0, 0.0, 0.0, 0.0, 0.0, gun, way.stance, true, false, true);
    f.moving = way.runs;
    f.lean = way.lean;
    f.legs = Default::default();
    f.stretched = true;
    f.kit.parts = Default::default();
    f.kit.other = None;
    f.scope = false;
    f
}

pub(super) fn model(f: &Fighter, way: Way, who: usize) -> Vec<Solid> {
    let doing = Doing { detailed: true, raised: way.raised, side: 0, goes: way.runs.then_some((0.0, 4.5)), ..Doing::default() };
    somebody(5, f, who, doing, [0.0; 2], 0.0012).all
}

pub(super) fn five(all: &[Solid], way: Way) -> Vec<Vec<u8>> {
    if way.stance == 2 {
        let mid = [0.0, 0.25, 0.0];
        return [(0.0, 6.0, 1.3), (-90.0, 6.0, 2.0), (-45.0, 20.0, 1.7), (90.0, 6.0, 2.0), (0.0, 89.0, 2.0)].iter().map(|v| view(all, v.0, v.1, mid, v.2, SIDE)).collect();
    }
    let mid = [0.0, if way.stance == 1 { 0.8 } else { 1.27 }, 0.15];
    [0.0, -90.0, -45.0, 90.0, 180.0].iter().map(|a| view(all, *a, 6.0, mid, 1.15, SIDE)).collect()
}

/// Every gun in every stance from five sides (before, his left, aslant, his right, behind or above).
#[test]
#[ignore]
fn hands_look_stances() {
    let who = 3;
    for gun in 0..4u8 {
        let b = plain(gun);
        let rows: Vec<Vec<Vec<u8>>> = WAYS.iter().map(|w| five(&model(&one(&b, gun, *w), *w, who), *w)).collect();
        sheet(&format!("stance_{gun}"), SIDE, &rows);
    }
}

fn game_picture(b: &Battle, name: &str) {
    let f = b.clear_frame();
    save(name, f.width as usize, f.height as usize, &f.rgb);
}

/// What he sees of it: through the camera on his chest, by the eye, over the shoulder.
#[test]
#[ignore]
fn hands_look_own() {
    use super::super::StepInput;
    for gun in 0..4u8 {
        for (name, keys, buttons) in [("ease", vec![], vec![]), ("aim", vec![], vec!["1"]), ("run", vec!["w", "LeftShift"], vec![]), ("crouch", vec!["c"], vec![])] {
            let mut b = plain(gun);
            let input = StepInput { buttons: buttons.iter().map(|k| k.to_string()).collect(), ..StepInput::hold(&keys, 24) };
            b.act_unseen(&[input]).expect("he can");
            game_picture(&b, &format!("own_{gun}_{name}_chest"));
            b.config.body_camera = false;
            game_picture(&b, &format!("own_{gun}_{name}_eye"));
            b.third = true;
            game_picture(&b, &format!("own_{gun}_{name}_shoulder"));
        }
    }
}

/// A picture made half as large.
fn halved(w: usize, h: usize, rgb: &[u8]) -> (usize, usize, Vec<u8>) {
    let (a, b) = (w / 2, h / 2);
    let mut out = vec![0u8; a * b * 3];
    for (y, x, c) in (0..b).flat_map(|y| (0..a).flat_map(move |x| (0..3).map(move |c| (y, x, c)))) {
        let at = |dx: usize, dy: usize| u32::from(rgb[((2 * y + dy) * w + 2 * x + dx) * 3 + c]);
        out[(y * a + x) * 3 + c] = ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8;
    }
    (a, b, out)
}

/// So many pictures of one size, four in a row.
fn strip(name: &str, w: usize, h: usize, of: &[Vec<u8>]) {
    let (cols, rows) = (4, of.len().div_ceil(4));
    let mut all = vec![255u8; cols * w * rows * h * 3];
    for (k, one) in of.iter().enumerate() {
        for y in 0..h {
            let at = ((k / cols * h + y) * cols * w + k % cols * w) * 3;
            all[at..at + (w - 3) * 3].copy_from_slice(&one[y * w * 3..(y * w + w - 3) * 3]);
        }
    }
    save(name, cols * w, rows * h, &all);
}

const SHOWS: [(&str, Act, bool); 9] = [
    ("tactical", Act::FromVest { quick: false }, false),
    ("empty", Act::FromVest { quick: true }, true),
    ("bag", Act::FromBag { quick: false }, false),
    ("bagempty", Act::FromBag { quick: true }, true),
    ("check", Act::ChecksMagazine, false),
    ("press", Act::LoadsRounds, false),
    ("unload", Act::Unloads, false),
    ("throw", Act::ChecksMagazine, false),
    ("heal", Act::ChecksMagazine, false),
];

/// Every handling of every gun, twelve moments of it, through his own camera and from before him on his left. `ONLY=empty_1` for some of them.
#[test]
#[ignore]
fn hands_look_films() {
    let only = std::env::var("ONLY").unwrap_or_default();
    for (gun, (name, act, empty)) in (0..4u8).flat_map(|g| SHOWS.into_iter().map(move |s| (g, s))) {
        let full = format!("{name}_{gun}");
        if !only.is_empty() && !only.split(',').any(|o| full.starts_with(o)) {
            continue;
        }
        if matches!(name, "bag" | "bagempty" | "check" | "press" | "unload" | "throw" | "heal") && gun != 0 && only.is_empty() {
            continue;
        }
        let b = plain(gun);
        let way = Way { name: "ease", stance: 0, raised: 0.0, runs: false, lean: 0.0 };
        let (mut own, mut other) = (Vec::new(), Vec::new());
        for k in 0..12 {
            let part = k as f32 / 11.0;
            let (mut c, mut f) = (b.clone(), one(&b, gun, way));
            let mag = if empty { 0 } else { 12 };
            (c.fighters[0].mag, f.mag) = (mag, mag);
            match name {
                "throw" => (c.fighters[0].throw_left, f.throw_left) = (18 - (part * 17.0) as u32, 18 - (part * 17.0) as u32),
                "heal" => (c.fighters[0].heal_left, f.heal_left) = (180 - (part * 179.0) as u32, 180 - (part * 179.0) as u32),
                _ => {
                    let size = if name == "press" { [30, 30, 25, 20][usize::from(gun)] } else { f.kit.parts.holds(gun) };
                    let cycle = matches!(act, Act::LoadsRounds | Act::Unloads);
                    let part = if cycle { k as f32 / 12.0 } else { part * 0.999 + 0.0005 };
                    SHOWN.with(|s| s.set(Some(Handled { act, part, size, rounds: 7, next: (30, 30), empty, seconds: 3.0, settled: 1.0 })));
                    (c.fighters[0].reload_left, f.reload_left) = (1, 1);
                }
            }
            let frame = c.clear_frame();
            own.push(halved(frame.width as usize, frame.height as usize, &frame.rgb).2);
            let all = model(&f, way, 3);
            other.push(view(&all, -40.0, 12.0, [0.0, 1.15, 0.2], 1.25, SIDE));
            SHOWN.with(|s| s.set(None));
        }
        strip(&format!("film_{full}_own"), 512, 288, &own);
        strip(&format!("film_{full}_other"), SIDE, SIDE, &other);
    }
}

/// What is looked at for a test: a handling by its name, and how many steps it takes.
fn acts(gun: u8) -> Vec<(&'static str, Option<(Act, bool)>, u32)> {
    let own = super::super::real::GUNS[usize::from(gun)];
    vec![
        ("nothing", None, 1),
        ("tactical", Some((Act::FromVest { quick: false }, false)), own.reload),
        ("empty", Some((Act::FromVest { quick: true }, true)), own.reload_empty),
        ("quick magazine", Some((Act::FromVest { quick: true }, true)), (own.reload_empty as f32 * 0.7).round() as u32),
        ("bag", Some((Act::FromBag { quick: false }, false)), own.reload + 75),
        ("bag, empty", Some((Act::FromBag { quick: true }, true)), own.reload_empty + 75),
        ("check", Some((Act::ChecksMagazine, false)), 75),
        ("press", Some((Act::LoadsRounds, false)), 10),
        ("unload", Some((Act::Unloads, false)), 18),
        ("throw", None, 18),
        ("heal", None, 180),
    ]
}

/// The arms of somebody at one step of a handling.
fn at(b: &Battle, gun: u8, way: Way, name: &str, act: Option<(Act, bool)>, n: u32, k: u32) -> super::rig::Rig {
    let mut f = one(b, gun, way);
    let empty = act.is_some_and(|a| a.1);
    f.mag = if empty { 0 } else { 12 };
    match name {
        "throw" if k < n => f.throw_left = n - k,
        "heal" if k < n => f.heal_left = n - k,
        _ => {}
    }
    SHOWN.with(|s| {
        s.set(act.map(|(act, empty)| {
            let part = if matches!(act, Act::LoadsRounds | Act::Unloads) { (k % n) as f32 / n as f32 } else { k as f32 / n as f32 };
            Handled { act, part, size: 30, rounds: 7, next: (30, 30), empty, seconds: n as f32 / 30.0, settled: 1.0 }
        }))
    });
    if act.is_some() {
        f.reload_left = (n - k).max(1);
    }
    let doing = Doing { detailed: true, raised: way.raised, goes: way.runs.then_some((0.0, 4.5)), ..Doing::default() };
    let r = super::rig::rig(super::rig::posed(5, &f, 3, doing, [0.0; 2]), &f, doing, 1.0);
    SHOWN.with(|s| s.set(None));
    r
}

/// For every gun, stance and moment of every handling: the arms are those of a man, each hand is on the gun or on its way, nothing goes through him, and
/// nothing moves faster than a hand can.
#[test]
fn arms_and_hands_are_as_a_man_has_them() {
    use super::rig::{Hand, FOREARM, FORE_WRIST, GRIP_WRIST, UPPER_ARM};
    let mut wrong: Vec<String> = Vec::new();
    for gun in 0..4u8 {
        let b = plain(gun);
        for way in WAYS {
            for (name, act, n) in acts(gun) {
                // Pressing and unloading begin and end in the middle of the thing.
                let to = if matches!(name, "press" | "unload") { n * 2 } else { n };
                let mut last: Option<super::rig::Rig> = None;
                for k in 0..=to {
                    let r = at(&b, gun, way, name, act, n, k);
                    let mut say = |what: String| wrong.push(format!("gun {gun}, {}, {name}, step {k} of {n}: {what}", way.name));
                    let p = &r.pose;
                    let up = unit(sub(p.neck, p.hips));
                    for side in 0..2 {
                        let who = ["left", "right"][side];
                        let (s, e, w) = (r.shoulder[side], r.elbow[side], r.wrist[side]);
                        let (upper, fore) = (len(sub(e, s)), len(sub(w, e)));
                        if !(UPPER_ARM - 0.005..UPPER_ARM + 0.005).contains(&upper) || !(FOREARM - 0.04..FOREARM + 0.035).contains(&fore) {
                            say(format!("{who} arm is {upper:.3} and {fore:.3} long"));
                        }
                        if let Some((grip, dir, gup)) = p.gun {
                            let g = super::reloads::Frame { o: grip, a: super::solid::frame(dir, gup) };
                            let wants = match r.hand[side] {
                                Hand::Grip => Some(g.at(GRIP_WRIST)),
                                Hand::Fore(z) => Some(g.at(add(FORE_WRIST, [0.0, 0.0, z]))),
                                Hand::Free(palm, _) => Some(palm.wrist()),
                                Hand::Loose(_) => None,
                            };
                            if let Some(gap) = wants.map(|v| len(sub(v, w))).filter(|gap| *gap > 0.012) {
                                say(format!("{who} arm ends {gap:.3} short of its hand"));
                            }
                        }
                        // No wrist inside of the trunk: beside its axis by half its depth, or before or behind it.
                        let along = sub(p.neck, p.hips);
                        let t = (dot(sub(w, p.hips), along) / dot(along, along)).clamp(0.08, 0.86);
                        let off = sub(sub(w, p.hips), mul(along, t));
                        let fore_way = unit(cross(unit(sub(p.across[1], mul(up, dot(p.across[1], up)))), up));
                        let deep = dot(off, fore_way);
                        let aside = len(sub(off, mul(fore_way, deep)));
                        if way.stance < 2 && deep.abs() < 0.085 && aside < 0.12 {
                            say(format!("{who} wrist in his chest: {deep:.3} deep, {aside:.3} aside"));
                        }
                        if e[1] < 0.02 {
                            say(format!("{who} elbow in the ground at {:.3}", e[1]));
                        }
                        let over = dot(sub(e, s), r.chest.a[1]);
                        if name != "throw" && over > 0.035 {
                            say(format!("{who} elbow {over:.3} above its shoulder"));
                        }
                        if let Some(l) = &last {
                            let (hand, elbow) = (len(sub(w, l.wrist[side])), len(sub(e, l.elbow[side])));
                            // A throwing arm is the fastest thing a man has, and faster than what is asked of it here.
                            let (most_hand, most_elbow) = if name == "throw" { (0.20, 0.25) } else { (0.12, 0.15) };
                            if hand > most_hand || elbow > most_elbow {
                                say(format!("{who} hand goes {hand:.3} and elbow {elbow:.3} in one step"));
                            }
                        }
                    }
                    if let Some(a) = r.act {
                        // A magazine is in the gun, in a hand, on the ground, or just now in the pouch or the bag.
                        let palm = match r.hand[0] { Hand::Free(p, _) => Some(p.at), _ => None };
                        let put_away = palm.is_some_and(|v| len(sub(v, r.chest.at([-0.095, -0.265, 0.200]))) < 0.22);
                        // With the bag it lies in a pouch while the hand is busy with the straps.
                        if !a.in_gun && a.held.is_none() && a.fallen.is_none() && !put_away && !name.starts_with("bag") {
                            say("no magazine anywhere".into());
                        }
                        if a.fallen.is_some_and(|m| m.top[1] < 0.0) {
                            say("the fallen magazine is under the ground".into());
                        }
                    }
                    last = Some(r);
                }
            }
        }
    }
    let n = wrong.len();
    // One of each kind of fault is enough to read.
    wrong.dedup_by_key(|w| w.split(", step").next().map(str::to_owned));
    assert!(n == 0, "{n} faults, among them:\n{}", wrong.into_iter().take(80).collect::<Vec<_>>().join("\n"));
}

/// A reload, a bag and a handful of cartridges crouched, on his front, from the side and from before.
#[test]
#[ignore]
fn hands_look_low() {
    for (name, stance, act) in [("crouch", 1, Act::FromVest { quick: true }), ("lie", 2, Act::FromVest { quick: true }), ("crouchbag", 1, Act::FromBag { quick: false }), ("liepress", 2, Act::LoadsRounds), ("crouchpress", 1, Act::LoadsRounds)] {
        let b = plain(0);
        let way = Way { name: "low", stance, raised: 0.0, runs: false, lean: 0.0 };
        let mut of: Vec<Vec<u8>> = Vec::new();
        for (from, high) in [(-40.0, 14.0), (80.0, 8.0)] {
            for k in 0..8 {
                let mut f = one(&b, 0, way);
                f.mag = 0;
                let part = if act == Act::LoadsRounds { k as f32 / 8.0 } else { (k as f32 + 0.5) / 8.0 };
                SHOWN.with(|s| s.set(Some(Handled { act, part, size: 30, rounds: 7, next: (30, 30), empty: act != Act::LoadsRounds, seconds: 3.0, settled: 1.0 })));
                f.reload_left = 1;
                let (mid, wide) = if stance == 2 { ([0.0, 0.25, 0.1], 1.4) } else { ([0.0, 0.75, 0.1], 1.25) };
                of.push(view(&model(&f, way, 3), from, high, mid, wide, SIDE));
                SHOWN.with(|s| s.set(None));
            }
        }
        strip(&format!("low_{name}"), SIDE, SIDE, &of);
    }
}

/// By the rules of magazines themselves: a reload out of the vest, one out of the bag, and rounds pressed in one by one, step by step.
#[test]
fn what_the_rules_of_magazines_say_is_what_the_hands_do() {
    use super::super::magazines::Magazine;
    use super::super::StepInput;
    use super::reloads::now;
    for (keys, mags, vest, wants) in [
        (vec!["r"], vec![(30u8, 30u8)], true, Act::FromVest { quick: false }),
        (vec!["LeftShift", "r"], vec![(30, 30)], true, Act::FromVest { quick: true }),
        (vec!["r"], vec![(30, 0), (20, 20)], false, Act::FromBag { quick: false }),
    ] {
        let mut b = plain(0);
        b.config.magazines = true;
        let f = &mut b.fighters[0];
        (f.mag, f.spare, f.vest) = (3, 60, vest);
        f.mags.all = mags.iter().map(|(size, rounds)| Magazine { gun: 0, size: *size, rounds: *rounds, kind: 0 }).collect();
        b.act_unseen(&[StepInput::hold(&keys, 1)]).expect("he can");
        let (mut last, mut steps) = (0.0, 0);
        while let Some(h) = now(b.player()) {
            assert_eq!(h.act, wants);
            assert!(h.part >= last && h.part - last < 0.05, "{} after {last}", h.part);
            (last, steps) = (h.part, steps + 1);
            b.act_unseen(&[StepInput::wait(1)]).expect("he can");
            assert!(steps < 600);
        }
        assert!(last > 0.95 && steps > 40, "{wants:?}: {last} after {steps}");
    }
    let mut b = plain(0);
    b.config.magazines = true;
    let f = &mut b.fighters[0];
    (f.mag, f.spare) = (30, 10);
    f.mags.all = vec![Magazine { gun: 0, size: 30, rounds: 0, kind: 0 }];
    b.act_unseen(&[StepInput::hold(&["r"], 1)]).expect("he can");
    let mut seen = Vec::new();
    while let Some(h) = now(b.player()) {
        assert_eq!(h.act, Act::LoadsRounds);
        seen.push((h.rounds, h.part, h.settled));
        b.act_unseen(&[StepInput::wait(1)]).expect("he can");
        assert!(seen.len() < 600);
    }
    assert!(seen[0].2 < 0.2 && seen.last().is_some_and(|s| s.0 >= 9 && s.2 == 1.0), "{seen:?}");
}
