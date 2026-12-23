use sandbox_game::fps::{crosshair, look_up, render, Hit, Light, Pose};
use sandbox_game::observer::{run_ladder_live_with, Tactics};
use sandbox_game::{BlockId, GameAction, GameState, HostileMob};

const LIGHT: Light = Light { seed: 5, min_level: 0.5, noise: 8 };

fn world() -> GameState {
    let mut g = GameState::new(9, (48, 48), (24.0, 24.0));
    g.raise_hills(3);
    g
}

#[test]
fn watching_a_walk_changes_nothing_about_it() {
    let (mut plain, mut watched) = (world(), world());
    let to = (24..40).flat_map(|x| (24..40).map(move |z| (x, z))).filter(|c| plain.block_at(c.0, c.1).is_none()).max().unwrap();
    let walk = GameAction::MoveTo { x: to.0 as f32 + 0.5, z: to.1 as f32 + 0.5 };
    let ticks = plain.action_ticks(&walk);
    plain.apply_live(&walk).unwrap();
    let mut left = Vec::new();
    watched
        .apply_live_watching(&walk, &mut |game, n| {
            assert!(game.player.x >= 23.9 && game.player.x <= to.0 as f32 + 0.6);
            left.push(n);
        })
        .unwrap();
    assert_eq!(left, (0..ticks).rev().collect::<Vec<_>>());
    assert_eq!((plain.tick, plain.player.x, plain.player.health), (watched.tick, watched.player.x, watched.player.health));
    assert_eq!(plain.mobs, watched.mobs);
}

#[test]
fn a_refused_walk_takes_no_time_and_shows_nothing() {
    let mut g = world();
    let blocked = *g.blocks.keys().next().unwrap();
    let mut calls = 0;
    let refused = g.apply_live_watching(&GameAction::MoveTo { x: blocked.0 as f32 + 0.5, z: blocked.1 as f32 + 0.5 }, &mut |_, _| calls += 1);
    assert!(refused.is_err());
    assert_eq!((calls, g.tick), (0, 0));
}

#[test]
fn a_texture_pack_changes_the_picture_but_not_the_world() {
    let plain = world();
    let mut packed = plain.clone();
    packed.pack = 77;
    let pose = Pose { x: 24.5, z: 24.5, yaw: 0.4, pitch: -0.45 };
    assert_ne!(render(&plain, &pose, &LIGHT, 1), render(&packed, &pose, &LIGHT, 1));
    assert_eq!(render(&packed, &pose, &LIGHT, 1), render(&packed.clone(), &pose, &LIGHT, 1));
    let mut other = packed.clone();
    other.pack = 78;
    assert_ne!(render(&packed, &pose, &LIGHT, 1), render(&other, &pose, &LIGHT, 1));
    assert_eq!(crosshair(&plain, &pose), crosshair(&packed, &pose));
}

#[test]
fn the_truth_behind_a_pixel_follows_the_world() {
    let mut g = GameState::new(9, (32, 32), (4.0, 16.0));
    g.blocks.clear();
    g.mobs.clear();
    g.blocks.insert((8, 16), BlockId::Log);
    let pose = Pose::aim(4.5, 16.5, (8.0, 0.5, 16.5));
    let (hit, distance, face) = look_up(&g, &pose, 160.0, 120.0).unwrap();
    assert_eq!((hit, face), (Hit::Block(8, 16), 2));
    assert!((distance - 3.67).abs() < 0.1, "{distance}");
    // The same place after the block is gone and a mob stands there.
    g.blocks.clear();
    g.mobs.push(HostileMob { id: 3, kind: "zombie".into(), x: 8, z: 16, hp: 4, max_hp: 4 });
    assert_eq!(look_up(&g, &pose, 160.0, 120.0).unwrap().0, Hit::Mob(3));
}

#[test]
fn roving_eyes_with_a_memory_climb_higher_than_standing_ones() {
    // Perfect reading of what the pictures show, in both cases.
    let play = |tactics: Tactics| -> f64 {
        (1001..1007u64)
            .map(|seed| {
                let mut g = GameState::new(seed, (48, 48), (24.0, 24.0));
                g.raise_hills(3);
                run_ladder_live_with(&mut g, 6000, Light { seed, ..LIGHT }, tactics);
                g.milestones.score_pct
            })
            .sum::<f64>()
            / 6.0
    };
    let standing = Tactics { told: true, in_view: true, think: 1, look_behind: true, natural_only: true, ..Tactics::default() };
    let roving = Tactics { persist: true, track: true, rove: true, ..standing };
    let (a, b) = (play(standing), play(roving));
    assert!(b > a + 10.0, "standing {a:.1}, roving {b:.1}");
}

#[test]
fn a_cool_head_survives_a_crowd_with_eyes_that_err() {
    // Sixteen mobs, and a reader that goes wrong half as often again as the learned one.
    let play = |alert: bool| -> f64 {
        let eyes = Tactics { told: true, in_view: true, slips: 1.5, think: 1, look_behind: true, natural_only: true, ..Tactics::default() };
        (53005..53009u64)
            .map(|seed| {
                let mut g = GameState::new(seed, (48, 48), (24.0, 24.0));
                g.raise_hills(3);
                g.crowd(16);
                assert_eq!(g.mobs.len(), 16);
                run_ladder_live_with(&mut g, 6000, Light { seed, ..LIGHT }, Tactics { persist: true, track: true, rove: true, wary: true, alert, ..eyes });
                g.milestones.score_pct as f64
            })
            .sum::<f64>()
            / 4.0
    };
    let (before, after) = (play(false), play(true));
    assert!(after > 90.0 && after > before + 20.0, "{before} -> {after}");
}
