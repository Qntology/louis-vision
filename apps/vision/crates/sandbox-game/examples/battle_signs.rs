//! What the player reads off pictures that come from somewhere else: `battle_signs < PICTURES`. Before every picture (1024x576, 3 bytes a point) stands
//! one byte: 0 read it as it is, 1 put our own small stream on it first. For every picture one line: the signs, its place, the zone and what the quick eye
//! says. scripts/real_stream.py of the benchmark harness sends a match through a true H.264 stream and sets the answers beside each other.

use std::io::{Read, Write};

use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::player::{read_map, read_place, read_signs};
use sandbox_game::battleground::senses::{Senses, SightKind};
use sandbox_game::battleground::video::streamed;
use sandbox_game::render::GameFrame;

fn main() -> anyhow::Result<()> {
    let mut eyes = Learned::own(&lv_core::device::select_device()?)?;
    let (mut input, mut out) = (std::io::BufReader::with_capacity(1 << 22, std::io::stdin()), std::io::stdout());
    let mut how = [0u8];
    while input.read(&mut how)? == 1 {
        let mut frame = GameFrame { width: 1024, height: 576, rgb: vec![0; 1024 * 576 * 3] };
        input.read_exact(&mut frame.rgb)?;
        if how[0] == 1 {
            frame = streamed(&frame, 10.0);
        }
        let s = read_signs(&frame);
        let h = s.heading.unwrap_or(0.0);
        let whole = s.map_open.then(|| read_map(&frame, h)).flatten();
        let look = eyes.look_at_picture(&frame);
        let of = |kind: SightKind| look.sights.iter().filter(|s| s.kind == kind).map(|s| [s.right, s.up]).collect::<Vec<_>>();
        let said = serde_json::json!({
            "signs": {"heading": s.heading.map(|h| h.to_degrees().round()), "health": s.health_read.then(|| s.health.round()), "mag": s.mag, "spare": s.spare, "medkits": s.medkits, "grenades": s.grenades,
                "smokes": s.smokes, "stuns": s.stuns, "clock": s.clock, "map_open": s.map_open, "hurt": s.hurt, "aloft": s.aloft, "single": s.single, "can_pick": s.can_pick, "can_drive": s.can_drive, "speed": s.speed, "tile": s.tile},
            "place": s.map_open.then(|| read_place(&frame, h)).flatten(), "zone": whole.map(|w| w.next_zone),
            "people": of(SightKind::Person), "things": of(SightKind::Thing), "ways": look.ways,
        });
        writeln!(out, "{said}")?;
    }
    Ok(())
}
