//! To look at the things of out of doors: an empty yard under both skies, the things put in it, and pictures from 4, 12 and 40 m. No game is changed for it:
//! a match on a small island is emptied of everything that stands and its land is laid flat, as the yards of the raids are.
//!
//! `THINGS_DIR=dir [THINGS=name,name] <test program> things_are_looked_at --ignored --nocapture`

use std::sync::Arc;

use super::foundry::Meadow;
use super::heavy_things::Wagon;
use super::land::{Cover, Land};
use super::outdoor_things::Out;
use super::vehicles::{car_colour, Bed, Body, State};
use super::wall_things::{Sandbags, Stance};
use super::works_things::wires_between;
use super::yard_things::{Bin, Spoil};
use super::{Battle, BattleConfig};

const SIZE: f32 = 200.0;
const MID: f32 = 100.0;

/// A thing in a scene: what, where from its middle, and turned by how much.
type Item = (Out, [f32; 2], f32);

fn yard(misty: bool) -> Battle {
    let config = BattleConfig { mode: super::raid::Mode::Zone, misty, size_m: SIZE, bots: 1, ..BattleConfig::raid(0.0) };
    let mut b = Battle::new(3, config);
    let mut blocks = (*b.blocks).clone();
    for k in &mut blocks {
        (k.lo, k.hi, k.y) = ([-900.0; 2], [-900.0; 2], [-50.0, -49.0]);
    }
    b.blocks = Arc::new(blocks);
    let meadows = [
        Meadow { lo: [0.0, 0.0], hi: [200.0, 96.0], cover: Cover::Village, rise: 0.0, open: [true, true] },
        Meadow { lo: [0.0, 96.0], hi: [200.0, 106.0], cover: Cover::Road, rise: 0.0, open: [true, true] },
        Meadow { lo: [0.0, 106.0], hi: [200.0, 200.0], cover: Cover::Village, rise: 0.0, open: [true, true] },
    ];
    b.land = Arc::new(Land::laid(SIZE, 3, &meadows, &[]));
    b.green = None;
    b.loot.clear();
    // Its houses would still be painted: their floors on the ground and their walls far off.
    // The houses of the island would still be painted, their floors and stairs: houses anew that are none, and their own far off.
    for h in Arc::make_mut(&mut b.houses) {
        (h.lo, h.hi) = ([-900.0; 2], [-899.0; 2]);
        h.openings.clear();
        h.stairs = None;
    }
    b.homes = Some(Arc::new(super::houses::Homes::build(3, &mut [], &mut Vec::new(), 256)));
    b.lying.clear();
    let other = &mut b.fighters[1];
    (other.x, other.z) = (5.0, 5.0);
    b.third = false;
    b
}

/// The picture of the scene from `far` m off its middle, looking at it along `way`, at the height `aim`.
fn picture(b: &mut Battle, scene: &[Item], far: f32, way: f32, aim: f32) -> (Vec<u8>, usize, usize, f32) {
    let land = b.land.clone();
    let props: Vec<_> = scene.iter().filter_map(|(what, [x, z], angle)| what.clone().leans([MID + x, MID + z], None, *angle).drawn(&land)).collect();
    // Never from within a thing or against it: the camera steps back until there is a metre of air.
    let (sin, cos) = way.sin_cos();
    let mut far = far;
    while props.iter().any(|p: &super::props::Prop| (p.hi[1] - p.lo[1]).min(p.hi[0] - p.lo[0]) < 12.0 && (0..2).all(|k| { let c = MID - far * [sin, cos][k]; c > p.lo[k] - 1.0 && c < p.hi[k] + 1.0 })) {
        far += 0.5;
    }
    let homes = b.homes.as_mut().expect("a close match has homes");
    Arc::get_mut(homes).expect("nobody else holds them").props = props;
    let me = &mut b.fighters[0];
    (me.x, me.z, me.yaw) = (MID - far * sin, MID - far * cos, way);
    me.y = land.height(me.x, me.z);
    me.pitch = ((aim - 1.6) / far.max(5.0)).atan();
    let since = std::time::Instant::now();
    let f = b.frame();
    (f.rgb, f.width as usize, f.height as usize, since.elapsed().as_secs_f32() * 1000.0)
}

fn row(all: &[Out], apart: f32, angle: f32) -> Vec<Item> {
    let n = all.len() as f32;
    all.iter().enumerate().map(|(k, o)| (o.clone(), [(k as f32 - (n - 1.0) / 2.0) * apart, 0.0], angle)).collect()
}

/// The scenes: a name, what stands in it, and the height to look at.
fn scenes() -> Vec<(&'static str, Vec<Item>, f32)> {
    let car = |body, seed: u32, state| Out::Car { body, c: car_colour(seed), state, seed };
    let lorry = |bed, seed: u32, state| Out::Lorry { bed, c: car_colour(seed + 3), state, seed };
    use State::*;
    let quarter = std::f32::consts::FRAC_PI_2;
    vec![
        ("cars", row(&[car(Body::Hatchback, 1, Whole), car(Body::Saloon, 2, Whole), car(Body::Estate, 3, Whole)], 3.1, quarter), 0.8),
        ("vans", row(&[car(Body::Van, 4, Whole), car(Body::Minibus, 5, Whole), car(Body::Pickup, 6, Whole)], 3.4, quarter), 1.0),
        ("side", vec![(car(Body::Saloon, 2, Whole), [0.0, 0.0], 0.0), (car(Body::Hatchback, 9, Whole), [-5.0, 0.0], 0.0), (car(Body::Estate, 12, Whole), [5.4, 0.0], 0.0)], 0.8),
        ("wrecks", row(&[car(Body::Hatchback, 11, Wrecked), car(Body::Saloon, 14, Burnt), car(Body::Van, 17, Wrecked)], 3.4, quarter + 0.25), 0.8),
        ("lorries", row(&[lorry(Bed::Flat, 1, Whole), lorry(Bed::Box, 2, Whole), lorry(Bed::Tank, 3, Whole)], 4.6, quarter - 0.5), 1.6),
        ("bus", vec![(Out::Bus { c: [150.0, 110.0, 50.0], state: Whole, seed: 2 }, [-1.0, 0.0], -0.3), (Out::Bus { c: [80.0, 110.0, 120.0], state: Wrecked, seed: 4 }, [1.0, 6.0], 0.1)], 1.6),
        ("tram", vec![(Out::Tram { c: [128.0, 46.0, 38.0], state: Whole, seed: 1 }, [0.0, 0.0], -0.35), (Out::Rails { long: 24.0, seed: 2 }, [0.0, 0.0], -0.35)], 1.8),
        ("tank", vec![(Out::Tank { c: [84.0, 90.0, 62.0], state: Whole, seed: 5 }, [-3.5, 0.0], 0.55), (Out::Carrier { c: [88.0, 94.0, 66.0], state: Whole, seed: 3 }, [4.5, 1.0], 0.7)], 1.4),
        ("wagons", vec![(Out::Wagon { kind: Wagon::Open, c: [112.0, 60.0, 44.0], seed: 1 }, [-13.0, 0.0], 0.0), (Out::Wagon { kind: Wagon::Closed, c: [100.0, 56.0, 42.0], seed: 2 }, [0.0, 0.0], 0.0), (Out::Wagon { kind: Wagon::Tank, c: [60.0, 70.0, 80.0], seed: 3 }, [13.0, 0.0], 0.0), (Out::Rails { long: 40.0, seed: 3 }, [0.0, 0.0], 0.0)], 2.0),
        ("engine", vec![(Out::Locomotive { c: [64.0, 92.0, 72.0], seed: 2 }, [1.0, 0.0], -0.4), (Out::Rails { long: 22.0, seed: 4 }, [1.0, 0.0], -0.4), (Out::BufferStop { c: [140.0, 50.0, 40.0] }, [-9.0, -4.0], 0.9)], 2.0),
        ("machines", vec![(Out::ForkLift { c: [176.0, 138.0, 40.0], seed: 3 }, [-3.5, -1.0], 0.5), (Out::Excavator { c: [176.0, 132.0, 40.0], seed: 2 }, [3.0, 1.0], 0.3)], 1.4),
        ("containers", vec![(Out::Container { long: false, c: [120.0, 56.0, 40.0], open: false, seed: 2 }, [-3.4, 2.0], -0.7), (Out::Container { long: false, c: [56.0, 82.0, 96.0], open: true, seed: 1 }, [3.4, 0.0], 3.6), (Out::Container { long: true, c: [80.0, 96.0, 64.0], open: false, seed: 4 }, [0.0, 7.0], 0.1), (Out::Skip { c: [168.0, 130.0, 44.0], seed: 3 }, [-1.0, -2.2], 0.2)], 1.3),
        ("stacks", vec![(Out::Pallets { n: 7, seed: 1 }, [-3.6, 0.0], 0.4), (Out::PipeStack { seed: 2 }, [-0.9, 0.8], 0.3), (Out::CableDrum { seed: 2 }, [1.8, 0.0], 0.9), (Out::CableDrum { seed: 7 }, [3.2, 0.9], 0.2), (Out::Tyres { seed: 2 }, [3.8, -0.9], 0.2), (Out::Crates { seed: 2 }, [-2.2, -1.4], -0.3), (Out::Jerrycans { seed: 3 }, [0.2, -1.5], 0.4), (Out::Planks { seed: 1 }, [0.6, 3.0], 0.05), (Out::Beams { seed: 1 }, [-4.5, 3.2], -0.4), (Out::PipeStack { seed: 1 }, [5.0, 3.5], 0.5)], 0.6),
        ("heaps", vec![(Out::Heap { what: Spoil::Sand, seed: 1 }, [-4.5, 0.0], 0.0), (Out::Heap { what: Spoil::Gravel, seed: 2 }, [0.0, 1.0], 0.0), (Out::Heap { what: Spoil::Rubble, seed: 3 }, [4.5, 0.0], 0.0), (Out::CementMixer { c: [176.0, 100.0, 40.0], seed: 1 }, [-1.8, -1.8], 0.4), (Out::Scaffold { fields: 2, tiers: 2, seed: 1 }, [2.0, 5.5], 0.1)], 0.8),
        ("street", vec![(Out::BusStop { c: [66.0, 90.0, 84.0], seed: 1 }, [-3.5, 2.0], 3.3), (Out::Bench { c: [140.0, 100.0, 60.0], seed: 1 }, [0.2, 0.0], 3.6), (Out::Bin { what: Bin::Litter, c: [56.0, 72.0, 60.0], seed: 1 }, [1.6, -0.2], 0.0), (Out::NoticePillar { seed: 2 }, [2.6, 1.6], 0.0), (Out::PhoneBox { c: [140.0, 48.0, 40.0], seed: 3 }, [4.0, 0.5], 3.7), (Out::Kiosk { c: [60.0, 100.0, 120.0], seed: 1 }, [5.0, 4.5], 3.3)], 1.3),
        ("refuse", vec![(Out::Bin { what: Bin::Wheeled, c: [60.0, 86.0, 62.0], seed: 1 }, [-2.6, 0.0], 0.5), (Out::Bin { what: Bin::Large, c: [70.0, 82.0, 96.0], seed: 3 }, [-1.0, 0.6], 0.2), (Out::RubbishBags { seed: 5 }, [0.5, -0.2], 0.0), (Out::Trolley { seed: 2 }, [1.8, -0.4], 0.5), (Out::TrolleyShelter { seed: 2 }, [4.2, 1.0], 0.3)], 0.7),
        ("play", vec![(Out::Swing { c: [60.0, 100.0, 130.0], seed: 1 }, [-4.0, 0.0], 0.3), (Out::Slide { c: [150.0, 70.0, 48.0], seed: 2 }, [0.5, -0.3], 0.2), (Out::ClimbingFrame { c: [170.0, 140.0, 50.0], seed: 2 }, [4.0, 1.0], 0.0), (Out::ClimbingFrame { c: [70.0, 110.0, 80.0], seed: 1 }, [2.0, 4.5], 0.0)], 1.0),
        ("monument", vec![(Out::Monument { seed: 2 }, [-3.5, 1.0], 0.5), (Out::Monument { seed: 3 }, [4.0, 2.0], 0.3), (Out::FlagPole { high: 9.0, c: [130.0, 44.0, 36.0], seed: 1 }, [0.5, -1.0], 0.0)], 3.0),
        ("watch", vec![(Out::GuardTower { seed: 2 }, [-4.0, 0.0], 0.4), (Out::GuardTower { seed: 1 }, [4.0, 5.0], 0.2), (Out::RadarDome { seed: 1 }, [4.5, -0.5], 0.0)], 3.5),
        ("camp", vec![(Out::Tent { c: [92.0, 96.0, 66.0], seed: 2 }, [-3.5, 2.0], -0.9), (Out::Tent { c: [130.0, 112.0, 76.0], seed: 3 }, [0.6, 1.2], -1.2), (Out::CampFire { burns: true, seed: 2 }, [0.0, -1.0], 0.0), (Out::FieldKitchen { seed: 2 }, [3.0, -0.4], 0.4), (Out::CamoNet { seed: 1 }, [5.0, 4.0], 0.2)], 1.0),
        ("power", {
            let pylon = |x: f32, z: f32, high: f32| Out::Pylon { high, seed: 2 }.stands([MID + x, MID + z], Some(1.0), 0);
            let pole = |x: f32, concrete: bool| Out::PowerPole { high: 9.0, concrete, seed: 3 }.stands([MID + x, MID - 6.0], Some(1.0), 0);
            let (a, b, c, d) = (pylon(-18.0, 14.0, 22.0), pylon(20.0, 14.0, 24.0), pole(-7.0, true), pole(7.0, false));
            let mut all: Vec<_> = [&a, &b, &c, &d].into_iter().cloned().chain(wires_between(&a, &b, 1.6)).chain(wires_between(&c, &d, 0.5)).map(|s| (s.what, [s.at[0] - MID, s.at[1] - MID], 0.0)).collect();
            all.extend([(Out::Transformer { seed: 1 }, [-2.5, -2.0], 0.3), (Out::Cabinet { seed: 2 }, [1.0, -3.5], 3.4), (Out::Cabinet { seed: 3 }, [2.6, -3.3], 3.4), (Out::FloodLight { lit: false }, [4.0, -2.0], 3.6), (Out::ParkLamp { high: 3.5, seed: 0 }, [5.5, -4.0], 0.0), (Out::ParkLamp { high: 3.5, seed: 1 }, [-6.0, -3.5], 0.0), (Out::DoubleLamp { high: 8.0 }, [10.0, -1.0], 0.3)]);
            all
        }, 5.0),
        ("pipes", vec![(Out::HeatPipes { long: 12.0, high: 0.7, seed: 1 }, [-10.9, 3.0], 0.0), (Out::PipePortal { wide: 7.0, low: 0.7, high: 4.4, seed: 1 }, [0.0, 3.0], 0.0), (Out::HeatPipes { long: 9.0, high: 0.7, seed: 1 }, [8.9, 3.0], 0.0), (Out::PipeBend { high: 0.7, seed: 1 }, [15.0, 3.0], 0.0), (Out::Valve { seed: 2 }, [-2.0, -1.5], 0.25), (Out::LowPipe { long: 10.0, seed: 3 }, [3.0, -0.5], 0.15)], 1.5),
        ("tanks", vec![(Out::GasTank { c: [150.0, 148.0, 136.0], seed: 2 }, [-2.0, 0.0], 0.3), (Out::WaterTower { seed: 2 }, [-13.0, 14.0], 0.0), (Out::Silo { seed: 1 }, [7.0, 5.0], 0.4), (Out::Chimney { high: 30.0, seed: 2 }, [16.0, 18.0], 0.0), (Out::Chimney { high: 24.0, seed: 1 }, [1.0, 22.0], 0.0)], 6.0),
        ("fences", vec![(Out::Panel { stance: Stance::Upright, wire: true, seed: 1 }, [-6.25, 0.0], 0.0), (Out::Panel { stance: Stance::Upright, wire: true, seed: 2 }, [-3.75, 0.0], 0.0), (Out::Panel { stance: Stance::Upright, wire: false, seed: 5 }, [-1.25, 0.0], 0.0), (Out::Panel { stance: Stance::Leaning, wire: false, seed: 3 }, [1.25, 0.0], 0.0), (Out::Panel { stance: Stance::Fallen, wire: false, seed: 4 }, [3.75, 0.0], 0.0), (Out::ChainLink { gap: false, seed: 2 }, [6.25, 0.0], 0.0), (Out::ChainLink { gap: true, seed: 1 }, [8.75, 0.0], 0.0), (Out::IronFence { seed: 2 }, [-3.75, -2.5], 0.0), (Out::IronFence { seed: 1 }, [-1.25, -2.5], 0.0), (Out::RazorCoil { long: 3.0, seed: 1 }, [3.0, -2.5], 0.1)], 1.2),
        ("barriers", vec![(Out::Gate { open: 0.0, c: [66.0, 92.0, 80.0], seed: 1 }, [-5.0, 2.0], 0.0), (Out::Booth { c: [150.0, 140.0, 110.0], seed: 2 }, [-1.0, 2.5], 3.5), (Out::LiftBarrier { up: false, seed: 1 }, [2.5, 1.0], 0.0), (Out::GuardRail { seed: 2 }, [7.0, 0.0], 0.2), (Out::ConcreteBlock { cube: false, seed: 3 }, [-3.0, -1.5], 0.2), (Out::ConcreteBlock { cube: true, seed: 2 }, [-0.9, -1.5], 0.5), (Out::Hedgehog { seed: 1 }, [1.0, -2.0], 0.0), (Out::Hedgehog { seed: 5 }, [2.8, -2.2], 0.0), (Out::SandbagWall { line: Sandbags::Curved, seed: 1 }, [5.5, -2.0], 0.3), (Out::SandbagWall { line: Sandbags::Slot, seed: 2 }, [-6.0, -2.0], -0.2)], 0.9),
        ("crane", vec![(Out::TowerCrane { high: 26.0, jib: 24.0, c: [176.0, 132.0, 40.0], seed: 5 }, [0.0, 4.0], 0.2)], 12.0),
    ]
}

#[test]
#[ignore = "only to look at"]
fn things_are_looked_at() {
    let dir = std::env::var("THINGS_DIR").expect("THINGS_DIR says where to");
    std::fs::create_dir_all(&dir).expect("a folder");
    let asked = std::env::var("THINGS").ok();
    let mut yards = [yard(true), yard(false)];
    let far: Vec<f32> = std::env::var("FAR").map_or_else(|_| vec![4.0, 12.0, 40.0], |s| s.split(',').map(|v| v.parse().expect("metres")).collect());
    for (name, scene, aim) in scenes() {
        if asked.as_ref().is_some_and(|a| !a.split(',').any(|w| w == name)) {
            continue;
        }
        let solids: Vec<usize> = scene.iter().map(|(w, _, _)| w.clone().stands([50.0, 50.0], None, 0).drawn(&yards[0].land).map_or(0, |p| p.solids.len())).collect();
        let mut times = Vec::new();
        for (light, b) in ["mist", "flat"].iter().zip(&mut yards) {
            for d in &far {
                let (rgb, w, h, ms) = picture(b, &scene, *d, 0.45, aim);
                times.push(ms.round() as u32);
                std::fs::write(format!("{dir}/{name}_{light}_{d:.0}.ppm"), [format!("P6 {w} {h} 255\n").into_bytes(), rgb].concat()).expect("written");
            }
        }
        println!("{name}: {solids:?} solids; {times:?} ms");
    }
}
