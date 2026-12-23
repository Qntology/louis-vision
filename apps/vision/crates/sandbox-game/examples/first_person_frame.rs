//! Write the four first-person frames of one look around as binary PPM files.
//!
//!   cargo run -p sandbox-game --example first_person_frame -- OUT_DIR SEED X Z

use sandbox_game::fps::{render, Light, Pose};
use sandbox_game::GameState;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let number = |i: usize| args[i].parse::<f32>().expect("a number");
    let seed = number(2) as u64;
    let game = GameState::new(seed, (32, 32), (16.0, 16.0));
    for i in 0..4 {
        let pose = Pose { x: number(3), z: number(4), yaw: i as f32 * std::f32::consts::FRAC_PI_2, pitch: -0.45 };
        let frame = render(&game, &pose, &Light { seed, min_level: 0.5, noise: 20 }, i);
        let mut file = format!("P6 {} {} 255\n", frame.width, frame.height).into_bytes();
        file.extend(&frame.rgb);
        std::fs::write(format!("{}/look_{i}.ppm", args[1]), file).expect("write frame");
    }
}
