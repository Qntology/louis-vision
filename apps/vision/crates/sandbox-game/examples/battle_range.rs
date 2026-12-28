//! The shooting range by the real numbers, every case with every other: `battle_range`, one line of JSON a case.

use sandbox_game::battleground::real::{shooting_range, Lane, SPEED, SPRINT, SPRINT_ARMED};

fn main() {
    for far in [10.0, 25.0, 50.0, 100.0, 150.0, 200.0, 300.0, 400.0] {
        for (stance, goes) in [(0, 0.0), (0, SPEED[0]), (0, SPRINT_ARMED), (0, SPRINT), (1, 0.0), (1, SPEED[1]), (2, 0.0), (2, SPEED[2])] {
            for armour in [false, true] {
                for leads in [false, true] {
                    let lane = Lane { far, goes, stance, armour, leads };
                    println!("{}", serde_json::json!({ "lane": lane, "shot": shooting_range(lane) }));
                }
            }
        }
    }
}
