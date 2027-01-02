//! More detail (`detailed`) is a matter of the picture and of nothing else: whoever is seen without it is seen with it, as large and in the same place, what
//! stops a look or a round is the same, and a match goes the same way step for step. These tests hold that.

use super::senses::people_shown;
use super::view::View;
use super::{Battle, BattleConfig, StepInput};

/// Without the voices of the floors: those are of the ground as it is painted, and a foot slips on it.
fn both(seed: u64) -> [Battle; 2] {
    [false, true].map(|detailed| {
        let mut b = Battle::new(seed, BattleConfig { size_m: 500.0, bots: 14, like: false, drones: false, body_camera: false, treads: false, detailed, ..BattleConfig::field() });
        (b.config.like, b.third, b.air) = (true, false, None);
        b
    })
}

/// The `k`th of some places about the villages and in the woods, with everybody else about him, near and far.
fn stand(b: &mut Battle, k: usize) -> bool {
    let v = b.land.villages[k % b.land.villages.len()];
    let way = k as f32 * 2.4;
    let far = v.r * (0.4 + 0.35 * (k % 5) as f32);
    let (x, z) = (v.x + way.sin() * far, v.z + way.cos() * far);
    if !b.free(x, z) || b.land.height(x, z) < 0.5 {
        return false;
    }
    let yaw = way + 2.0;
    b.set_down(x, z, yaw);
    for i in 1..b.fighters.len() {
        let (far, aside) = (3.0 + i as f32 * 4.3, 0.55 * (i as f32 * 1.7).sin());
        let (px, pz) = (x + (yaw + aside).sin() * far, z + (yaw + aside).cos() * far);
        let y = b.land.surface(px, pz);
        let f = &mut b.fighters[i];
        (f.x, f.y, f.z, f.yaw, f.stance, f.alive, f.health, f.fired_at) = (px, y, pz, i as f32, i % 3, true, 100.0, None);
        // All of them as they go: standing about with empty hands the detailed ones let their arms hang at their sides (figure/people.rs) and are narrower.
        f.moving = true;
    }
    true
}

#[test]
fn the_same_people_are_shown_with_it_and_without() {
    let (mut seen, mut looks) = (0, 0);
    for seed in [41u64, 42] {
        let [mut a, mut b] = both(seed);
        for k in 0..10 {
            if !stand(&mut a, k) || !stand(&mut b, k) {
                continue;
            }
            looks += 1;
            // The figures themselves have other outlines with more detail (figure/persons.rs), so points differ by a few of a hundred, and nobody comes or goes.
            let of = |g: &Battle| people_shown(g).iter().map(|s| (s.who, (s.points as f32, s.x, s.y))).collect::<std::collections::BTreeMap<_, _>>();
            let (p, q) = (of(&a), of(&b));
            for who in p.keys().chain(q.keys()) {
                let [(n, x, y), (m, u, v)] = [&p, &q].map(|s| s.get(who).copied().unwrap_or((0.0, f32::NAN, f32::NAN)));
                assert!((n - m).abs() < 16.0 + 0.12 * n.max(m), "seed {seed}, place {k}: {n} points of number {who} without, {m} with more detail");
                assert!(n.min(m) < 60.0 || (x - u).hypot(y - v) < 6.0, "seed {seed}, place {k}: number {who} at {x} {y} without, at {u} {v} with more detail");
            }
            seen += p.len();
        }
    }
    assert!(seen > 20 && looks > 8, "{seen} seen in {looks}");
}

/// What the painter itself says of whom every point of the picture is: leaves and blades have another edge, and there alone may a point differ.
#[test]
fn and_the_picture_itself_hides_nobody_more_or_less() {
    let (mut with, mut without, mut other) = (0usize, 0usize, 0usize);
    for seed in [41u64, 43] {
        let [mut a, mut b] = both(seed);
        for k in 0..8 {
            if !stand(&mut a, k) || !stand(&mut b, k) {
                continue;
            }
            for g in [&a, &b] {
                g.outdoors.prepare(&super::look::Style::of(g.seed, false), g.config.detailed);
            }
            let whose = |g: &Battle| View::of(g).columns(false, &|_| true).1;
            let (p, q) = (whose(&a), whose(&b));
            let all: Vec<(u16, u16)> = p.iter().flatten().copied().zip(q.iter().flatten().copied()).collect();
            without += all.iter().filter(|w| w.0 > 0).count();
            with += all.iter().filter(|w| w.1 > 0).count();
            other += all.iter().filter(|w| w.0 != w.1).count();
            // Nobody of whom more than a few points are seen is gone, or comes from nowhere.
            for who in 1..=a.fighters.len() as u16 {
                let (n, m) = (all.iter().filter(|w| w.0 == who).count(), all.iter().filter(|w| w.1 == who).count());
                assert!(n.abs_diff(m) < 40 + n.max(m) / 5, "seed {seed}, place {k}: {n} points of number {who} without, {m} with more detail");
            }
        }
    }
    println!("points of people without {without}, with {with}, other {other}");
    assert!(without > 5000 && (with as f32 / without as f32 - 1.0).abs() < 0.04 && other * 100 < without * 9, "{without} {with} {other}");
}

#[test]
fn a_look_and_a_round_are_stopped_by_the_same_and_a_match_goes_the_same_way() {
    let [mut a, mut b] = both(44);
    assert_eq!(a.blocks.len(), b.blocks.len());
    assert!(a.blocks.iter().zip(b.blocks.iter()).all(|(a, b)| (a.lo, a.hi, a.y, a.solid) == (b.lo, b.hi, b.y, b.solid)));
    let at = |g: &Battle, k: usize| { let (x, z) = (40.0 + (k * 37 % 420) as f32, 40.0 + (k * 91 % 420) as f32); [x, g.land.surface(x, z) + 1.4, z] };
    for k in 0..4000 {
        let (p, q) = (at(&a, k), at(&a, k + 1 + k % 7));
        assert_eq!(a.blocked(p, q), b.blocked(p, q));
    }
    for g in [&mut a, &mut b] {
        for _ in 0..12 {
            g.act_unseen(&[StepInput::wait(30)]).unwrap();
        }
    }
    let where_all = |g: &Battle| g.fighters.iter().flat_map(|f| [f.x, f.y, f.z, f.yaw, f.health]).map(f32::to_bits).collect::<Vec<_>>();
    assert_eq!(where_all(&a), where_all(&b));
}
