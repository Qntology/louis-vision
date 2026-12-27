//! What the robot's locator finds on its own pictures, and how long a picture takes: the dense patch head against the encoder's own pieces.
//!
//!   locate_robot MODEL_DIR HEAD_DIR FOUND.jsonl SEEDS SETTING…
//!
//! Scenes as in `tests/ml_ab.rs`: one thing ahead and one that looks like it behind it, on open and rugged ground, near and far, level and
//! looking down. The locator gets the picture and, as in the app, every name of the lexicon at once. The world knows what stands where; that is
//! written beside the points for whoever counts. SEEDS is `1,2,3,4`. SETTING is `head` or `tokens70`, `tokens280`…

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{anyhow, Result};
use lv_core::gemma_embed::{GemmaEmbedder, GemmaLoadOptions, SwitchingPolicy};
use premium_discount_distill::heads::{DensePatchHeadConfig, GemmaDensePatchHead};
use sandbox_runtime::vision_compat::{Gemma2Locator, Pieces, Rgb, SemanticLocator};
use sandbox_runtime::{NoiseCfg, Runtime, RuntimeConfig};
use sandbox_world::world::{DropItem, Node};
use sandbox_world::{Camera, ItemKind, NodeKind, TerrainKind, World};
use serde_json::json;

const LEXICON: &str = include_str!("../../../data/world_lexicon.json");
const THINGS: [&str; 9] = ["tree", "boulder", "coal_ore", "iron_ore_node", "log", "stone", "coal", "iron_ore", "parcel"];

fn place(world: &mut World, name: &str, id: u32, x: f32, z: f32) {
    let node = |kind| Node { id, kind, x, z, hp: 10.0, max_hp: 10.0 };
    let item = |kind| DropItem::whole(id, kind, x, z);
    match name {
        "tree" => world.nodes.push(node(NodeKind::Tree)),
        "boulder" => world.nodes.push(node(NodeKind::Boulder)),
        "coal_ore" => world.nodes.push(node(NodeKind::CoalOre)),
        "iron_ore_node" => world.nodes.push(node(NodeKind::IronOre)),
        "log" => world.drops.push(item(ItemKind::Log)),
        "stone" => world.drops.push(item(ItemKind::Stone)),
        "coal" => world.drops.push(item(ItemKind::Coal)),
        "iron_ore" => world.drops.push(item(ItemKind::IronOre)),
        _ => world.drops.push(item(ItemKind::Parcel)),
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [model, head, found, seeds, settings @ ..] = &args[..] else { return Err(anyhow!("locate_robot MODEL_DIR HEAD_DIR FOUND.jsonl SEEDS SETTING…")) };
    let mut scenes = Vec::new();
    for seed in seeds.split(',') {
        let seed: u64 = seed.parse()?;
        for terrain in [TerrainKind::Open, TerrainKind::Rugged] {
            let cfg = RuntimeConfig { seed, noise: NoiseCfg::none(), parcels: Some(0), terrain, ..RuntimeConfig::default() };
            let empty = Runtime::new(cfg, LEXICON, None)?.world().clone();
            for (k, thing) in THINGS.iter().enumerate() {
                for (far, tilt) in [(2.0f32, 0.0f32), (2.0, 30.0), (4.0, 0.0), (7.0, 0.0)] {
                    let mut world = empty.clone();
                    world.nodes.clear();
                    world.drops.clear();
                    let (x, z, yaw) = (world.agent.x, world.agent.z, world.agent.yaw);
                    let at = |d: f32, side: f32| (x + d * yaw.cos() - side * yaw.sin(), z + d * yaw.sin() + side * yaw.cos());
                    let side = [-0.6f32, 0.0, 0.6][(k + seed as usize) % 3];
                    let (px, pz) = at(far, side);
                    place(&mut world, thing, 9001, px, pz);
                    let other = sandbox_runtime::perception::look_alike(thing).unwrap_or("stone");
                    let (px, pz) = at(far + 1.5, side - 1.2);
                    place(&mut world, other, 9002, px, pz);
                    let frame = world.render(&Camera { pitch_deg: Camera::default().pitch_deg - tilt, ..Camera::default() });
                    let seen: Vec<_> = sandbox_runtime::ml::KeyTruth::capture(&world, &frame).objects.iter().map(|o| json!({"name": o.label, "pixels": o.pixels, "box": o.bbox})).collect();
                    let rgb = Rgb::new(frame.width as u32, frame.height as u32, frame.rgb);
                    scenes.push((format!("s{seed} {terrain:?} {thing} {far}m {tilt}deg"), rgb, seen));
                }
            }
        }
    }
    let labels = sandbox_runtime::MlPipeline::stand_in(&sandbox_search::Lexicon::from_json(LEXICON)?, 1).labels().to_vec();
    let device = lv_core::device::select_device()?;
    let name = lv_core::device::device_label(&device);
    let options = GemmaLoadOptions { switching: SwitchingPolicy::StrictThreeWay, ..Default::default() };
    let embedder = Arc::new(GemmaEmbedder::load_with_on(Path::new(model), options, device.clone())?);
    let head = Arc::new(GemmaDensePatchHead::from_safetensors(&Path::new(head).join("gemma_dense_patch_head.safetensors"), DensePatchHeadConfig::default(), &device)?);
    println!("ROBOT opened on {name}, space {}, {} scenes, {} names", embedder.space_tag(), scenes.len(), labels.len());
    let mut out = std::io::BufWriter::new(std::fs::File::create(found)?);
    for setting in settings {
        let mut eyes = Gemma2Locator::new(Arc::clone(&embedder), Arc::clone(&head), name.as_str());
        eyes.pieces = setting.strip_prefix("tokens").map_or(Ok(Pieces::Head), |most| most.parse().map(Pieces::Tokens))?;
        let started = Instant::now();
        eyes.locate(&scenes[0].1, &labels)?; // loads what it needs and makes the vectors of the names
        let first = started.elapsed();
        let mut times = Vec::with_capacity(scenes.len());
        for (scene, rgb, seen) in &scenes {
            let started = Instant::now();
            let points = eyes.locate(rgb, &labels)?;
            times.push(started.elapsed().as_secs_f64() * 1000.0);
            let points: Vec<_> = points.iter().map(|p| json!({"name": p.label, "x": p.px, "y": p.py, "score": p.score})).collect();
            writeln!(out, "{}", json!({"scene": scene, "setting": setting, "points": points, "seen": seen}))?;
        }
        times.sort_by(f64::total_cmp);
        println!("ROBOT {setting}: {} pictures of {} x {}, {:.0} ms each in the middle, {:.0} at the slowest twentieth, {:.0} for the first",
            times.len(), scenes[0].1.width, scenes[0].1.height, times[times.len() / 2], times[times.len() * 19 / 20], first.as_secs_f64() * 1000.0);
    }
    out.flush()?;
    println!("ROBOT_END");
    lv_core::device::rocm_exit_now_if_used(0);
    Ok(())
}
