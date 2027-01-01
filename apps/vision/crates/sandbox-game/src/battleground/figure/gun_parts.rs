//! What is fixed to a gun as forms (form.rs): sights on their mounts, devices before the muzzle as large as their calibre asks, grips, lamps, lasers. Shapes of
//! their class and nobody's make. Measures read on 2027-01-01 off public lists: a holographic sight is 97 mm long, 58 wide and 74 high, a compact scope of four
//! powers 147 by 50, silencers are 38 mm thick and 130 to 200 long. The others are assumed.

use std::sync::OnceLock;

use super::form::{bowed, oblong, pocket, through, Work, P};
use super::gun_bodies::{bent, Body, Dress, Goes, Shop, When, ACROSS, BORE, FAR, MID, NEAR, RAIL_TOP};
use super::people::MUZZLE;
use super::solid::V;

/// A round head with fine teeth to turn it by, from one place to another.
fn knob(w: &mut Work, a: V, b: V, r: f32, teeth: usize) {
    let line: Vec<P> = (0..teeth * 2).map(|k| { let t = k as f32 * std::f32::consts::PI / teeth as f32; let r = if k % 2 == 0 { r } else { r - 0.0006 }; (r * t.cos(), r * t.sin()) }).collect();
    let up = if (b[1] - a[1]).abs() > (b[0] - a[0]).abs() + (b[2] - a[2]).abs() { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    w.drawn(&line, &[a, b], up, &|_| 1.0, 0.0008);
}

/// A tube that is open at both ends, with its rims broken: how thick it is at some places.
fn tube(w: &mut Work, at: P, outside: &[P], wall: f32) {
    let (a, b) = (outside[0], outside[outside.len() - 1]);
    let mut line = vec![(a.0, a.1 - wall), (a.0, a.1 - 0.0005), (a.0 + 0.0005, a.1)];
    line.extend(&outside[1..outside.len() - 1]);
    line.extend([(b.0 - 0.0005, b.1), (b.0, b.1 - 0.0005), (b.0, b.1 - wall)]);
    // Inside it goes back the same way, nowhere wider than its ends leave it.
    line.extend([(b.0 - 0.0060, b.1 - wall - 0.0004), (a.0 + 0.0060, a.1 - wall - 0.0004), (a.0, a.1 - wall)]);
    w.lathe(at, &line, 28);
}

fn lens(w: &mut Work, at: P, z: f32, r: f32, bulge: f32) {
    // A lens bulges to the outside.
    let s = bulge.signum();
    let mut line: Vec<P> = (0..=4).map(|k| { let t = k as f32 / 4.0; (z + bulge * (1.0 - t * t), r * t) }).collect();
    line.extend([(z - s * 0.0010, r), (z - s * 0.0010, 0.0)]);
    if s > 0.0 {
        line.reverse();
    }
    w.lathe(at, &line, 24);
}

/// The clamp that holds something on a rail: a foot, a jaw on its right, nuts on the left.
fn clamp(w: &mut Work, z: [f32; 2], nuts: &[f32]) {
    let mid = (z[0] + z[1]) / 2.0;
    w.slab(&bowed(&[(z[0], RAIL_TOP - 0.0050, 0.001), (z[1], RAIL_TOP - 0.0050, 0.001), (z[1], RAIL_TOP + 0.0050, 0.002), (z[0], RAIL_TOP + 0.0050, 0.002)]), [-0.0136, -0.0100], 0.0008, 1, &[]);
    w.slab(&bowed(&[(z[0] + 0.001, RAIL_TOP - 0.0055, 0.001), (z[1] - 0.001, RAIL_TOP - 0.0055, 0.001), (z[1] - 0.001, RAIL_TOP + 0.0030, 0.002), (z[0] + 0.001, RAIL_TOP + 0.0030, 0.002)]), [0.0100, 0.0146], 0.0012, 1, &[]);
    w.brick([0.0, RAIL_TOP + 0.0028, mid], [0.0120, 0.0028, (z[1] - z[0]) / 2.0], 0.0008);
    for z in nuts {
        w.turned([-0.0130, RAIL_TOP - 0.0015, *z], [-0.0200, RAIL_TOP - 0.0015, *z], &[(0.0, 0.0), (0.0, 0.0050), (0.0010, 0.0058), (0.0050, 0.0058), (0.0060, 0.0048), (0.0060, 0.0)], 6);
        w.screw(1.0, 0.0146, (*z, RAIL_TOP - 0.0015), 0.0032);
    }
}

/// A ring about a tube with its halves screwed together.
fn ring(w: &mut Work, y: f32, z: f32, r: f32) {
    let (half, out) = (0.0092, r + 0.0042);
    w.lathe((0.0, y), &[(z - half, r), (z - half, out - 0.0008), (z - half + 0.0008, out), (z + half - 0.0008, out), (z + half, out - 0.0008), (z + half, r), (z - half, r)], 28);
    w.twice(|w, s| {
        w.brick([s * (out + 0.0008), y, z], [0.0034, 0.0062, half], 0.0010);
        w.brick([s * (out + 0.0038), y, z], [0.0006, 0.0005, half + 0.0001], 0.0);
        for dz in [-0.0048, 0.0048] {
            w.turned([s * (out + 0.0012), y + 0.0055, z + dz], [s * (out + 0.0012), y + 0.0085, z + dz], &[(0.0, 0.0), (0.0, 0.0024), (0.0022, 0.0024), (0.0026, 0.0018), (0.0026, 0.0)], 10);
        }
    });
}

/// A sight on its mount, in the frame of the gun. They stand where the rail is, on whatever gun.
pub fn sight(kind: u8) -> Option<&'static Body> {
    static ALL: [OnceLock<Body>; 6] = [OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let k = (kind as usize).checked_sub(1).filter(|k| *k < 6)?;
    Some(ALL[k].get_or_init(|| {
        let mut s = Shop::default();
        match k {
            0 => dot(&mut s),
            1 => window(&mut s),
            2 => prism(&mut s, [-0.0100, 0.0800], 0.0740, [0.0158, 0.0172]),
            3 => prism(&mut s, [-0.0270, 0.0920], 0.0760, [0.0168, 0.0205]),
            4 => compact(&mut s),
            _ => large(&mut s),
        }
        s.done()
    }))
}

fn dot(s: &mut Shop) {
    use Dress::*;
    let y = 0.0755;
    s.of(Black, FAR, |w| {
        tube(w, (0.0, y), &[(0.0180, 0.0146), (0.0230, 0.0146), (0.0235, 0.0140), (0.0740, 0.0140), (0.0745, 0.0146), (0.0820, 0.0146)], 0.0032);
        // What holds the light and its turns, below and about the tube.
        w.slab(&bowed(&[(0.0280, 0.0570, 0.002), (0.0700, 0.0570, 0.002), (0.0700, 0.0650, 0.003), (0.0640, 0.0680, 0.003), (0.0340, 0.0680, 0.003), (0.0280, 0.0650, 0.003)]), [-0.0130, 0.0130], 0.0024, 3, &[]);
        w.slab(&bowed(&[(0.0310, 0.0440, 0.0), (0.0670, 0.0440, 0.0), (0.0640, 0.0590, 0.002), (0.0340, 0.0590, 0.002)]), [-0.0098, 0.0098], 0.0016, 2, &[through(oblong((0.0490, 0.0525), (0.0095, 0.0030), 0.0028), 0.0007)]);
        clamp(w, [0.0300, 0.0680], &[0.0490]);
    });
    s.of(Black, MID, |w| {
        w.turned([0.0, y + 0.0125, 0.0520], [0.0, y + 0.0210, 0.0520], &[(0.0, 0.0), (0.0, 0.0078), (0.0050, 0.0078), (0.0055, 0.0070), (0.0080, 0.0070), (0.0085, 0.0062), (0.0085, 0.0)], 20);
        knob(w, [0.0125, y, 0.0500], [0.0215, y, 0.0500], 0.0102, 22);
        w.turned([0.0215, y, 0.0500], [0.0232, y, 0.0500], &[(0.0, 0.0), (0.0, 0.0085), (0.0012, 0.0080), (0.0012, 0.0)], 20);
        w.brick([0.0, y + 0.0212, 0.0520], [0.0042, 0.0004, 0.0008], 0.0);
    });
    s.of(White, NEAR * 0.55, |w| {
        w.brick([0.0229, y + 0.0045, 0.0500], [0.0002, 0.0014, 0.0004], 0.0);
        w.brick([0.0, y + 0.0216, 0.0470], [0.0005, 0.0002, 0.0012], 0.0);
    });
    s.of(Lens, FAR, |w| {
        lens(w, (0.0, y), 0.0770, 0.0112, 0.0008);
        lens(w, (0.0, y), 0.0220, 0.0112, -0.0006);
    });
}

fn window(s: &mut Shop) {
    use Dress::*;
    s.of(Black, FAR, |w| {
        // The body, a low box that rises to the hood.
        w.slab(&bowed(&[(-0.0020, 0.0450, 0.002), (0.0940, 0.0450, 0.002), (0.0940, 0.0590, 0.002), (0.0480, 0.0590, 0.0), (0.0440, 0.0650, 0.004), (0.0060, 0.0630, 0.005), (-0.0020, 0.0570, 0.004)]), [-0.0205, 0.0205], 0.0036, 3, &[pocket(-1, oblong((0.0250, 0.0530), (0.0180, 0.0035), 0.002), 0.0010, 0.0006)]);
        w.set([0.0, 0.0, 0.0], ACROSS, |w| {
            let line = bowed(&[(-0.0238, 0.0560, 0.002), (0.0238, 0.0560, 0.002), (0.0238, 0.0960, 0.005), (0.0190, 0.1010, 0.004), (-0.0190, 0.1010, 0.004), (-0.0238, 0.0960, 0.005)]);
            w.slab(&line, [0.0500, 0.0910], 0.0012, 1, &[through(oblong((0.0, 0.0788), (0.0180, 0.0160), 0.0035), 0.0010)]);
        });
        clamp(w, [0.0080, 0.0860], &[0.0700]);
        // Guards of thin metal beside the window, with a step in them.
        w.twice(|w, s| w.slab(&bowed(&[(0.0470, 0.0540, 0.002), (0.0930, 0.0540, 0.002), (0.0930, 0.0900, 0.005), (0.0860, 0.0980, 0.005), (0.0600, 0.0980, 0.008), (0.0470, 0.0760, 0.008)]), [s * 0.0250 - 0.0014, s * 0.0250 + 0.0014], 0.0007, 1, &[]));
    });
    s.of(Black, MID, |w| {
        w.turned([-0.0200, 0.0540, 0.0800], [-0.0275, 0.0540, 0.0800], &[(0.0, 0.0), (0.0, 0.0078), (0.0060, 0.0078), (0.0070, 0.0068), (0.0070, 0.0)], 20);
        w.slab(&bowed(&[(0.0180, 0.0380, 0.003), (0.0620, 0.0395, 0.003), (0.0620, 0.0455, 0.003), (0.0180, 0.0460, 0.003)]), [-0.0190, -0.0150], 0.0010, 2, &[]);
        w.twice(|w, s| {
            w.screw(s, 0.0264, (0.0560, 0.0590), 0.0024);
            w.screw(s, 0.0264, (0.0860, 0.0590), 0.0024);
        });
    });
    s.of(Pad, MID, |w| {
        // Two soft buttons at its back.
        w.twice(|w, s| w.set([s * 0.0085, 0.0545, 0.0], ACROSS, |w| w.slab(&oblong((0.0, 0.0), (0.0058, 0.0034), 0.002), [-0.0036, 0.0], 0.0010, 2, &[])));
    });
    s.of(White, NEAR * 0.55, |w| {
        w.twice(|w, s| w.set([s * 0.0085, 0.0545, 0.0], ACROSS, |w| w.slab(&bowed(&[(-0.0016, -s * 0.0012, 0.0), (0.0016, -s * 0.0012, 0.0), (0.0, s * 0.0016, 0.0)]), [-0.0038, -0.0035], 0.0, 1, &[])));
    });
    s.of(Lens, FAR, |w| {
        for z in [0.0560, 0.0850] {
            w.brick([0.0, 0.0788, z], [0.0182, 0.0162, 0.0010], 0.0);
        }
    });
}

/// A short scope with a prism in it: a housing, a hood over the front glass, the eyepiece with its ring of rubber, two caps.
fn prism(s: &mut Shop, [a, b]: [f32; 2], y: f32, [back, front]: [f32; 2]) {
    use Dress::*;
    let long = b - a;
    s.of(Black, FAR, |w| {
        let low = y - front - 0.0010;
        w.slab(&bowed(&[(a + 0.016, y - 0.0130, 0.003), (a + 0.030, low, 0.004), (b - 0.014, low, 0.003), (b - 0.014, y + front + 0.0005, 0.003), (a + long * 0.52, y + front + 0.0005, 0.005), (a + 0.022, y + 0.0155, 0.004), (a + 0.016, y + 0.0130, 0.002)]), [-front - 0.0004, front + 0.0004], 0.0052, 4, &[pocket(-1, oblong((a + long * 0.55, y), (long * 0.17, 0.0055), 0.002), 0.0009, 0.0007)]);
        tube(w, (0.0, y), &[(b - 0.0200, front), (b - 0.0080, front + 0.0010), (b - 0.0075, front + 0.0018), (b, front + 0.0018)], 0.0030);
        tube(w, (0.0, y), &[(a, back - 0.0005), (a + 0.0100, back), (a + 0.0200, back)], 0.0032);
        w.slab(&bowed(&[(a + long * 0.26, RAIL_TOP + 0.002, 0.0), (a + long * 0.86, RAIL_TOP + 0.002, 0.0), (a + long * 0.80, low + 0.002, 0.003), (a + long * 0.32, low + 0.002, 0.003)]), [-0.0105, 0.0105], 0.0018, 2, &[through(oblong((a + long * 0.56, (RAIL_TOP + 0.005 + low) / 2.0), (long * 0.12, 0.0018), 0.0016), 0.0005)]);
        clamp(w, [a + long * 0.24, a + long * 0.88], &[a + long * 0.38, a + long * 0.74]);
    });
    s.of(Pad, FAR, |w| {
        let mut line = vec![(a + 0.0050, 0.0), (a + 0.0050, back + 0.0012)];
        for k in 0..6 {
            let z = a + 0.0055 + 0.0018 * k as f32;
            line.extend([(z, back + 0.0022), (z + 0.0009, back + 0.0022), (z + 0.0010, back + 0.0012), (z + 0.0017, back + 0.0012)]);
        }
        line.extend([(a + 0.0168, back + 0.0008), (a + 0.0168, 0.0)]);
        w.lathe((0.0, y), &line, 28);
    });
    s.of(Black, MID, |w| {
        let z = a + long * 0.56;
        w.turned([0.0, y + front - 0.0010, z], [0.0, y + front + 0.0110, z], &[(0.0, 0.0), (0.0, 0.0086), (0.0040, 0.0086), (0.0045, 0.0078), (0.0100, 0.0078), (0.0110, 0.0068), (0.0110, 0.0)], 20);
        w.turned([front - 0.0010, y, z], [front + 0.0110, y, z], &[(0.0, 0.0), (0.0, 0.0086), (0.0040, 0.0086), (0.0045, 0.0078), (0.0100, 0.0078), (0.0110, 0.0068), (0.0110, 0.0)], 20);
        knob(w, [-front + 0.0010, y + 0.0020, z + 0.006], [-front - 0.0075, y + 0.0020, z + 0.006], 0.0088, 20);
        w.brick([0.0, y + front + 0.0111, z], [0.0044, 0.0003, 0.0008], 0.0);
        w.brick([front + 0.0111, y, z], [0.0003, 0.0044, 0.0008], 0.0);
    });
    s.of(Lens, FAR, |w| {
        lens(w, (0.0, y), b - 0.0065, front - 0.0012, 0.0016);
        lens(w, (0.0, y), a + 0.0042, back - 0.0038, -0.0010);
    });
}

/// Four powers: a cast body that narrows in its middle, caps with little straps, a strip on top that gathers light.
fn compact(s: &mut Shop) {
    use Dress::*;
    let (a, b, y) = (-0.0560, 0.0920, 0.0785);
    s.of(Black, FAR, |w| {
        w.grows(0.0, &[(a + 0.0180, y, 0.0178, 0.0178, 0.0178), (a + 0.0240, y, 0.0190, 0.0190, 0.0120), (a + 0.0500, y, 0.0186, 0.0190, 0.0090), (a + 0.0620, y, 0.0152, 0.0160, 0.0100), (a + 0.0840, y, 0.0150, 0.0156, 0.0120), (a + 0.1080, y, 0.0196, 0.0196, 0.0190), (a + 0.1260, y, 0.0212, 0.0212, 0.0212), (a + 0.1300, y, 0.0212, 0.0212, 0.0212)]);
        tube(w, (0.0, y), &[(b - 0.0220, 0.0212), (b - 0.0120, 0.0212), (b - 0.0115, 0.0222), (b, 0.0222)], 0.0036);
        tube(w, (0.0, y), &[(a, 0.0176), (a + 0.0100, 0.0180), (a + 0.0200, 0.0180)], 0.0036);
        w.slab(&bowed(&[(a + 0.0300, RAIL_TOP + 0.002, 0.0), (a + 0.1120, RAIL_TOP + 0.002, 0.0), (a + 0.1040, y - 0.0140, 0.004), (a + 0.0380, y - 0.0140, 0.004)]), [-0.0104, 0.0104], 0.0020, 2, &[through(oblong((a + 0.0710, 0.0560), (0.0190, 0.0046), 0.004), 0.0009)]);
        clamp(w, [a + 0.0280, a + 0.1140], &[a + 0.0460, a + 0.0960]);
        w.slab(&bowed(&[(a + 0.0520, y + 0.0130, 0.0), (a + 0.1180, y + 0.0170, 0.0), (a + 0.1120, y + 0.0222, 0.002), (a + 0.0560, y + 0.0205, 0.002)]), [-0.0052, 0.0052], 0.0014, 2, &[]);
    });
    s.of(Black, MID, |w| {
        let z = a + 0.0380;
        for (p, q) in [([0.0, y + 0.0180, z], [0.0, y + 0.0285, z]), ([0.0180, y, z], [0.0285, y, z])] {
            w.turned(p, q, &[(0.0, 0.0), (0.0, 0.0092), (0.0030, 0.0092), (0.0035, 0.0082), (0.0090, 0.0082), (0.0105, 0.0066), (0.0105, 0.0)], 20);
        }
        for (z, r) in [(a + 0.1180, 0.0216), (a + 0.0220, 0.0194)] {
            w.lathe((0.0, y), &[(z, 0.0), (z, r), (z + 0.0016, r), (z + 0.0016, 0.0)], 28);
        }
        w.twice(|w, s| w.screw(s, 0.0104, (a + 0.0710, 0.0660), 0.0026));
    });
    s.of(Red, NEAR, |w| w.bar([0.0, y + 0.0212, a + 0.0620], [0.0, y + 0.0228, a + 0.1080], 0.0011, 8));
    s.of(Pad, FAR, |w| {
        w.lathe((0.0, y), &[(a - 0.0020, 0.0140), (a - 0.0020, 0.0182), (a - 0.0008, 0.0192), (a + 0.0090, 0.0192), (a + 0.0100, 0.0184), (a + 0.0100, 0.0140), (a - 0.0020, 0.0140)], 28);
    });
    s.of(Lens, FAR, |w| {
        lens(w, (0.0, y), b - 0.0100, 0.0182, 0.0022);
        lens(w, (0.0, y), a + 0.0052, 0.0140, -0.0014);
    });
}

/// Six powers that can be turned down: a tube of 30 mm in two rings on one mount, a large front glass, three turrets, a ring to turn.
fn large(s: &mut Shop) {
    use Dress::*;
    let (a, b, y) = (-0.1050, 0.2120, 0.0800);
    s.of(Black, FAR, |w| {
        w.lathe((0.0, y), &[(a + 0.0300, 0.0), (a + 0.0300, 0.0206), (a + 0.0480, 0.0206), (a + 0.0520, 0.0200), (a + 0.0780, 0.0196), (a + 0.0860, 0.0152), (b - 0.0950, 0.0152), (b - 0.0560, 0.0262), (b - 0.0300, 0.0268), (b - 0.0300, 0.0)], 32);
        tube(w, (0.0, y), &[(b - 0.0420, 0.0268), (b - 0.0120, 0.0268), (b - 0.0115, 0.0278), (b, 0.0278)], 0.0034);
        tube(w, (0.0, y), &[(a, 0.0204), (a + 0.0160, 0.0212), (a + 0.0340, 0.0212)], 0.0034);
        // The saddle with its turrets.
        w.slab(&oblong((0.0420, y), (0.0190, 0.0175), 0.006), [-0.0175, 0.0175], 0.0060, 4, &[]);
        ring(w, y, 0.0060, 0.0152);
        ring(w, y, 0.0790, 0.0152);
        w.slab(&bowed(&[(-0.0060, RAIL_TOP + 0.002, 0.0), (0.0920, RAIL_TOP + 0.002, 0.0), (0.0900, y - 0.0150, 0.004), (0.0700, y - 0.0150, 0.004), (0.0620, 0.0560, 0.004), (0.0230, 0.0560, 0.004), (0.0150, y - 0.0150, 0.004), (-0.0040, y - 0.0150, 0.004)]), [-0.0094, 0.0094], 0.0018, 2, &[]);
        clamp(w, [-0.0080, 0.0940], &[0.0080, 0.0760]);
    });
    s.of(Black, MID, |w| {
        for (p, q, t) in [([0.0, y + 0.0150, 0.0420], [0.0, y + 0.0200, 0.0420], [0.0, y + 0.0345, 0.0420]), ([0.0150, y, 0.0420], [0.0200, y, 0.0420], [0.0330, y, 0.0420]), ([-0.0150, y, 0.0420], [-0.0200, y, 0.0420], [-0.0310, y, 0.0420])] {
            w.turned(p, q, &[(0.0, 0.0), (0.0, 0.0125), (0.0040, 0.0125), (0.0050, 0.0112), (0.0050, 0.0)], 24);
            knob(w, q, t, 0.0118, 26);
        }
        // Teeth on the ring that turns the power, and the tab on it.
        knob(w, [0.0, y, a + 0.0560], [0.0, y, a + 0.0700], 0.0214, 40);
        w.slab(&oblong((a + 0.0630, y + 0.0240), (0.0050, 0.0045), 0.002), [-0.0020, 0.0020], 0.0008, 1, &[]);
    });
    s.of(White, NEAR * 0.55, |w| {
        for k in 0..9 {
            let (sin, cos) = (k as f32 * 0.24 - 1.9).sin_cos();
            w.brick([0.0119 * sin, y + 0.0212, 0.0420 + 0.0119 * cos], [0.0002, if k % 4 == 0 { 0.0014 } else { 0.0008 }, 0.0002], 0.0);
        }
        for k in 0..4 {
            let (sin, cos) = (k as f32 * 0.3 - 0.9).sin_cos();
            w.brick([0.0207 * sin, y + 0.0207 * cos, a + 0.0505], [0.0006, 0.0006, 0.0014], 0.0);
        }
    });
    s.of(Lens, FAR, |w| {
        lens(w, (0.0, y), b - 0.0160, 0.0242, 0.0026);
        lens(w, (0.0, y), a + 0.0060, 0.0172, -0.0016);
    });
}

/// How thick and how long a silencer of this gun is, and the hole its rounds need.
const SIZES: [(f32, f32, f32); 4] = [(0.0190, 0.148, 0.0036), (0.0192, 0.168, 0.0046), (0.0180, 0.172, 0.0064), (0.0198, 0.186, 0.0046)];

/// What is before the muzzle of this gun: 1 a brake, 2 what hides the fire, 3 a silencer.
pub fn muzzle(kind: u8, gun: usize) -> Option<&'static Body> {
    static ALL: [OnceLock<Body>; 12] = [const { OnceLock::new() }; 12];
    let (k, g) = ((kind as usize).checked_sub(1).filter(|k| *k < 3)?, gun % 4);
    Some(ALL[g * 3 + k].get_or_init(|| {
        use Dress::*;
        let mut s = Shop::default();
        let (end, (r, long, hole)) = (MUZZLE[g], SIZES[g]);
        let big = [1.0, 1.12, 1.15, 1.16][g];
        match k {
            0 => {
                let (a, b, h) = (end - 0.0440, end + 0.0260 * big, 0.0118 * big);
                s.of(Steel, FAR, |w| {
                    let c = |k: f32| { let z = end - 0.0160 + 0.0155 * k * big; through(bowed(&[(z - 0.0036, BORE - h * 0.52, 0.002), (z + 0.0026, BORE - h * 0.52, 0.002), (z + 0.0052, BORE + h * 0.60, 0.002), (z - 0.0010, BORE + h * 0.60, 0.002)]), 0.0008) };
                    w.slab(&bowed(&[(a + 0.0140, BORE - h, 0.002), (b, BORE - h, 0.002), (b, BORE + h, 0.002), (a + 0.0140, BORE + h, 0.002)]), [-h, h], 0.0042, 4, &[c(0.0), c(1.0), c(2.0)]);
                    w.lathe((0.0, BORE), &[(a, 0.0), (a, h - 0.0020), (a + 0.0010, h - 0.0010), (a + 0.0150, h - 0.0010), (a + 0.0150, 0.0)], 24);
                });
                s.of(Hole, MID, |w| {
                    w.lathe((0.0, BORE), &[(b - 0.0002, 0.0), (b - 0.0002, hole * 1.25), (b + 0.0001, hole * 1.25), (b + 0.0001, 0.0)], 14);
                    for z in [-0.0060f32, 0.0080] {
                        w.twice(|w, s| w.brick([s * 0.0038, BORE + h - 0.0002, end + z], [0.0013, 0.0003, 0.0040], 0.0));
                    }
                });
            }
            1 => {
                let (a, b, h) = (end - 0.0400, end + 0.0270, 0.0112 * big);
                s.of(Steel, FAR, |w| {
                    w.lathe((0.0, BORE), &[(a, 0.0), (a, h - 0.0010), (a + 0.0010, h), (a + 0.0170, h), (a + 0.0180, h - 0.0012), (a + 0.0200, h - 0.0012), (a + 0.0210, h), (a + 0.0240, h), (a + 0.0240, 0.0)], 24);
                    w.twice(|w, s| w.brick([s * (h - 0.0008), BORE, a + 0.0085], [0.0010, 0.0052, 0.0050], 0.0003));
                    for k in 0..3 {
                        let mid = k as f32 * 2.0944 + 0.5236;
                        let arc = |r: f32, t: f32| ((mid + 0.72 * t).cos() * r, (mid + 0.72 * t).sin() * r);
                        let section: Vec<P> = [-1.0, -0.5, 0.0, 0.5, 1.0].iter().map(|t| arc(h, *t)).chain([1.0, 0.5, 0.0, -0.5, -1.0].iter().map(|t| arc(h * 0.56, *t))).collect();
                        w.drawn(&section, &[[0.0, BORE, a + 0.0230], [0.0, BORE, b]], [0.0, 1.0, 0.0], &|_| 1.0, 0.0010);
                    }
                });
                s.of(Hole, MID, |w| w.bar([0.0, BORE, a + 0.0239], [0.0, BORE, a + 0.0244], hole, 12));
            }
            _ => {
                let (a, b) = (end - 0.0400, end - 0.0400 + long);
                s.of(Black, FAR, |w| {
                    w.lathe((0.0, BORE), &[(a, 0.0), (a, r * 0.72), (a + 0.0010, r * 0.76), (a + 0.0080, r * 0.76), (a + 0.0100, r - 0.0012), (a + 0.0112, r), (a + 0.0260, r), (a + 0.0262, r - 0.0008), (a + 0.0274, r - 0.0008), (a + 0.0276, r), (b - 0.0150, r), (b - 0.0148, r - 0.0008), (b - 0.0136, r - 0.0008), (b - 0.0134, r), (b - 0.0016, r), (b, r - 0.0016), (b, hole * 1.9), (b - 0.0016, hole * 1.3), (b - 0.0100, hole * 1.3), (b - 0.0100, 0.0)], 36);
                    // Flats for the key, before, and grooves for the hand, behind.
                    for k in 0..18 {
                        let (sin, cos) = (k as f32 * std::f32::consts::TAU / 18.0).sin_cos();
                        w.brick([(r - 0.0001) * sin, BORE + (r - 0.0001) * cos, a + 0.0185], [0.0009, 0.0009, 0.0060], 0.0003);
                    }
                });
                s.of(Hole, MID, |w| w.bar([0.0, BORE, b - 0.0101], [0.0, BORE, b - 0.0097], hole * 1.25, 14));
                s.of(Grey, NEAR * 0.55, |w| {
                    // Lines cut into it that say nothing anybody could read.
                    for (k, l) in [0.016f32, 0.011].into_iter().enumerate() {
                        w.twice(|w, s| w.slab(&oblong((end + 0.030, BORE + 0.0016 - 0.0032 * k as f32), (l, 0.0006), 0.0003), [s * (r - 0.00005) - 0.0002, s * (r - 0.00005) + 0.0002], 0.0, 1, &[]));
                    }
                });
            }
        }
        s.done()
    }))
}

/// Where the underside and the side of the fore end of each gun are, and how far before its grip what is fixed there sits.
const UNDER: [f32; 4] = [-0.0205, -0.0325, -0.0292, -0.0278];
const BESIDE: [f32; 4] = [0.0225, 0.0222, 0.0206, 0.0212];
pub const HAND: [f32; 4] = [0.38, 0.36, 0.26, 0.44];

pub fn under(gun: usize) -> V {
    [0.0, UNDER[gun % 4], HAND[gun % 4] - 0.075]
}

pub fn beside(gun: usize) -> V {
    [BESIDE[gun % 4], 0.0050, HAND[gun % 4] - 0.060]
}

/// A grip under the fore end, about the place where it is fixed: 1 upright, 2 aslant, 3 a light one.
pub fn grip(kind: u8) -> Option<&'static Body> {
    static ALL: [OnceLock<Body>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let k = (kind as usize).checked_sub(1).filter(|k| *k < 3)?;
    Some(ALL[k].get_or_init(|| {
        use Dress::*;
        let mut s = Shop::default();
        s.of(Black, FAR, |w| {
            let long = if k == 1 { 0.0460 } else { 0.0210 };
            w.slab(&bowed(&[(-long, 0.0020, 0.0), (long, 0.0020, 0.0), (long, -0.0070, 0.002), (-long, -0.0070, 0.002)]), [-0.0124, 0.0124], 0.0016, 2, &[]);
            w.screw(-1.0, 0.0124, (0.0, -0.0025), 0.0036);
            w.screw(1.0, 0.0124, (0.0, -0.0025), 0.0036);
        });
        let ribbed = |w: &mut Work, long: f32, r: f32, many: usize| {
            let mut line = vec![(0.0, 0.0), (0.0, r + 0.0010), (0.0040, r + 0.0006), (0.0080, r)];
            for k in 0..many {
                let z = 0.0120 + (long - 0.0260) * k as f32 / many as f32;
                line.extend([(z, r), (z + 0.0010, r - 0.0011), (z + 0.0030, r - 0.0011), (z + 0.0040, r)]);
            }
            line.extend([(long - 0.0120, r), (long - 0.0110, r + 0.0008), (long - 0.0020, r + 0.0008), (long, r - 0.0012), (long, 0.0)]);
            w.turned([0.0, -0.0060, 0.0], [0.0, -0.0060 - long, -0.0060], &line, 28);
        };
        match k {
            0 => {
                s.of(Hold, FAR, |w| ribbed(w, 0.0900, 0.0142, 7));
                s.of(Black, MID, |w| w.turned([0.0, -0.0950, -0.0060], [0.0, -0.0985, -0.0062], &[(0.0, 0.0), (0.0, 0.0118), (0.0025, 0.0118), (0.0035, 0.0105), (0.0035, 0.0)], 24));
            }
            1 => s.of(Hold, FAR, |w| {
                let side = |s: i8| pocket(s, bowed(&[(-0.0300, -0.0120, 0.002), (0.0300, -0.0130, 0.003), (0.0260, -0.0250, 0.004), (0.0120, -0.0270, 0.004)]), 0.0010, 0.0008);
                w.slab(&bowed(&[(-0.0470, -0.0060, 0.001), (0.0440, -0.0060, 0.001), (0.0430, -0.0260, 0.006), (0.0290, -0.0370, 0.008), (0.0140, -0.0340, 0.014), (-0.0440, -0.0110, 0.003)]), [-0.0150, 0.0150], 0.0056, 5, &[side(-1), side(1)]);
            }),
            _ => {
                s.of(Hold, FAR, |w| ribbed(w, 0.0480, 0.0130, 3));
            }
        }
        s.done()
    }))
}

/// What is at the side of the fore end, about the place where it is fixed: 1 a lamp, 2 a laser. The lens of the lamp is a part of its own.
pub fn aside(kind: u8) -> Option<&'static Body> {
    static ALL: [OnceLock<Body>; 2] = [OnceLock::new(), OnceLock::new()];
    let k = (kind as usize).checked_sub(1).filter(|k| *k < 2)?;
    Some(ALL[k].get_or_init(|| {
        use Dress::*;
        let mut s = Shop::default();
        if k == 0 {
            let x = 0.0155;
            s.of(Black, FAR, |w| {
                w.slab(&bowed(&[(-0.0240, -0.0080, 0.002), (0.0120, -0.0080, 0.002), (0.0120, 0.0080, 0.002), (-0.0240, 0.0080, 0.002)]), [-0.0010, 0.0060], 0.0012, 1, &[]);
                let mut line = vec![(-0.0620, 0.0), (-0.0620, 0.0108), (-0.0610, 0.0118), (-0.0470, 0.0118), (-0.0460, 0.0108), (-0.0445, 0.0108), (-0.0435, 0.0122)];
                for k in 0..7 {
                    let z = -0.0400 + 0.0045 * k as f32;
                    line.extend([(z, 0.0122), (z + 0.0008, 0.0113), (z + 0.0020, 0.0113), (z + 0.0028, 0.0122)]);
                }
                line.extend([(0.0240, 0.0122), (0.0330, 0.0158), (0.0345, 0.0158), (0.0350, 0.0148), (0.0365, 0.0148), (0.0370, 0.0158), (0.0385, 0.0158), (0.0390, 0.0148), (0.0405, 0.0148), (0.0410, 0.0162), (0.0630, 0.0162), (0.0640, 0.0152), (0.0640, 0.0140), (0.0460, 0.0138), (0.0460, 0.0)]);
                w.lathe((x, 0.0), &line, 28);
                for k in 0..6 {
                    let (sin, cos) = (k as f32 * 1.0472).sin_cos();
                    w.brick([x + 0.0149 * sin, 0.0149 * cos, 0.0648], [0.0022, 0.0022, 0.0012], 0.0006);
                }
            });
            s.of(Pad, MID, |w| w.lathe((x, 0.0), &[(-0.0660, 0.0), (-0.0660, 0.0062), (-0.0645, 0.0078), (-0.0618, 0.0078), (-0.0618, 0.0)], 20));
            s.when(Lens, FAR, When::Lit, Goes::Still, |w| lens(w, (x, 0.0), 0.0602, 0.0137, 0.0010));
            // Unlit one sees the bowl that throws its light ahead, and the yellow square it comes from.
            s.when(Bright, FAR, When::Unlit, Goes::Still, |w| {
                let bowl: Vec<P> = (0..=8).map(|k| { let t = k as f32 / 8.0; (0.0605 - 0.0120 * (1.0 - t * t), 0.0030 + 0.0106 * t) }).collect();
                let mut line = vec![(0.0465, 0.0), (0.0465, 0.0137), (0.0605, 0.0137)];
                line.extend(bowl.iter().rev());
                line.push((0.0480, 0.0));
                w.lathe((x, 0.0), &line, 28);
            });
            s.when(White, FAR, When::Unlit, Goes::Still, |w| w.brick([x, 0.0, 0.0488], [0.0019, 0.0019, 0.0008], 0.0002));
        } else {
            s.of(Shell, FAR, |w| {
                w.slab(&bowed(&[(-0.0440, -0.0125, 0.003), (0.0250, -0.0125, 0.003), (0.0250, 0.0150, 0.004), (-0.0380, 0.0150, 0.004), (-0.0440, 0.0090, 0.004)]), [0.0, 0.0230], 0.0030, 3, &[pocket(1, oblong((-0.0120, 0.0020), (0.0190, 0.0080), 0.002), 0.0007, 0.0005)]);
            });
            s.of(Black, MID, |w| {
                for (x, y, r) in [(0.0070, 0.0068, 0.0062), (0.0165, -0.0040, 0.0054)] {
                    w.lathe((x, y), &[(0.0230, 0.0), (0.0230, r), (0.0290, r), (0.0298, r - 0.0008), (0.0298, r * 0.66), (0.0270, r * 0.66), (0.0270, 0.0)], 18);
                }
                w.turned([0.0115, 0.0150, 0.0100], [0.0115, 0.0190, 0.0100], &[(0.0, 0.0), (0.0, 0.0050), (0.0030, 0.0050), (0.0038, 0.0042), (0.0038, 0.0)], 16);
                knob(w, [0.0115, 0.0150, -0.0220], [0.0115, 0.0200, -0.0220], 0.0068, 16);
                w.slab(&bowed(&[(-0.0300, -0.0100, 0.002), (0.0080, -0.0100, 0.002), (0.0080, 0.0100, 0.002), (-0.0300, 0.0100, 0.002)]), [-0.0030, 0.0010], 0.0008, 1, &[]);
                // The wire to a switch beside the rail.
                bent(w, 0.0100, &[(-0.0430, -0.0020), (-0.0560, -0.0060), (-0.0700, 0.0020), (-0.0860, 0.0040)], (0.0016, 0.0016), 5);
            });
            s.when(White, NEAR, When::Always, Goes::Still, |w| w.slab(&oblong((-0.0120, 0.0020), (0.0150, 0.0050), 0.0006), [0.0220, 0.0226], 0.0, 1, &[]));
            s.of(Lens, MID, |w| lens(w, (0.0070, 0.0068), 0.0272, 0.0040, 0.0008));
            s.of(Red, MID, |w| lens(w, (0.0165, -0.0040), 0.0272, 0.0034, 0.0008));
        }
        s.done()
    }))
}

/// A loop of webbing at the end of a magazine, to draw it by.
pub fn pull() -> &'static Body {
    static ONE: OnceLock<Body> = OnceLock::new();
    ONE.get_or_init(|| {
        let mut s = Shop::default();
        s.of(Dress::Pad, FAR, |w| {
            w.strip(&super::gun_bodies::through_these(&[[0.0, 0.0120, -0.0250], [0.0, -0.0060, -0.0200], [0.0, -0.0240, -0.0100], [0.0, -0.0270, 0.0020], [0.0, -0.0200, 0.0130], [0.0, -0.0040, 0.0200], [0.0, 0.0120, 0.0240]], 4), [1.0, 0.0, 0.0], (0.0016, 0.0085), 0.0012);
        });
        s.done()
    })
}
