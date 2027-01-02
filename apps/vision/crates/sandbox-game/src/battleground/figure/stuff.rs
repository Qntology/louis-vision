//! What things are made of when they are drawn with `detailed`: cloth that hangs in folds and gathers dust, webbing with its seams, steel that is bare at its
//! edges, wood with a grain. All of it is said by the place on a solid, in metres, and gives way to its mean where a point of the picture is wider than the
//! mark, so that nothing flickers from afar. Every number is assumed, from how such things look in photographs; none of it is anybody's picture.

use super::super::look::Style;
use super::solid::{add, dot, lerp, mul, noise, step, sub, unit, Hit, Kind, Shape, Solid, V};

/// Dry dust, which settles on everything near the ground.
const DUST: V = [150.0, 132.0, 104.0];

fn grey(c: V) -> f32 {
    (c[0] * 2.0 + c[1] * 5.0 + c[2]) / 8.0
}

/// How far a hit on a flat side is from the next edge, in metres. Round things have none.
fn edge(s: &Solid, h: &Hit) -> f32 {
    let off = |k: usize| (1.0 - h.p[k].abs()).max(0.0) * s.long[k];
    match &s.shape {
        Shape::Cube => {
            let side = (0..3).max_by(|a, b| h.n[*a].abs().total_cmp(&h.n[*b].abs())).unwrap_or(0);
            off((side + 1) % 3).min(off((side + 2) % 3))
        }
        Shape::Drum if h.n[1].abs() < 0.5 => off(1),
        Shape::Drum => (1.0 - h.p[0].hypot(h.p[2])).max(0.0) * s.long[0],
        Shape::Hull(planes) => {
            // The second nearest plane: the nearest is the one that was met.
            let (mut one, mut two) = (f32::INFINITY, f32::INFINITY);
            for (n, high) in planes {
                let far = (high - dot(*n, h.p)).max(0.0);
                (one, two) = if far < one { (far, one) } else { (one, two.min(far)) };
            }
            two
        }
        _ => 1.0,
    }
}

/// As [`super::solid::skin`], for the kinds that only `detailed` has.
pub(super) fn skin(s: &Solid, h: &Hit, at: V, point: f32) -> (V, V, f32) {
    let (p, n) = (&s.paint, s.normal(h));
    let shows = |size: f32| 1.0 - step(size * 0.35, size * 1.1, point);
    let own = match (&s.on, &s.shape) {
        (Some((m, o)), _) => super::solid::into(m, sub(at, *o)),
        (_, Shape::Limb { .. }) => [h.p[0], h.p[1] + s.along, h.p[2]],
        (_, Shape::Hull(_)) => h.p,
        _ => [h.p[0] * s.long[0], h.p[1] * s.long[1], h.p[2] * s.long[2]],
    };
    let ways = s.on.map_or(s.axes, |(m, _)| m);
    // Soft noise by these counts to a metre: its height, and the normal leant by so much of its rise.
    let wave = |seed: u32, by: V, amp: f32, n: V| -> (f32, V) {
        let (v, g) = noise(p.seed ^ seed, [own[0] * by[0], own[1] * by[1], own[2] * by[2]]);
        let g = add(add(mul(ways[0], g[0]), mul(ways[1], g[1])), mul(ways[2], g[2]));
        (v, unit(sub(n, mul(sub(g, mul(n, dot(g, n))), amp))))
    };
    match p.kind {
        Kind::Drab => {
            let (mut c, mut n, mut deep) = (p.c, n, 1.0f32);
            let near = shows(0.06);
            if near > 0.02 {
                // Cloth hangs in long folds from where it is held and lies in rings where a limb bends.
                let (v, bent) = wave(1, [19.0, 6.0, 19.0], 0.50 * near, n);
                (n, deep) = (bent, deep * (1.0 - 0.34 * near * (0.55 - v).max(0.0) * 2.0));
                // And creases that run aslant: a sharp valley where soft noise crosses its middle.
                let (v, bent) = wave(33, [9.0, 12.0, 9.0], if p.seed & 1 == 0 { 0.30 } else { -0.30 } * near, n);
                let valley = 1.0 - (2.0 * v - 1.0).abs();
                (n, deep) = (bent, deep * (1.0 - 0.26 * near * step(0.80, 1.0, valley)));
                if let Shape::Limb { high, .. } = s.shape {
                    let k = (s.crease[0] * step(0.17, 0.02, h.p[1]) + s.crease[1] * step(0.17, 0.02, high - h.p[1])) * shows(0.04);
                    if k > 0.02 {
                        // Aslant round the limb, as it is drawn towards the joint.
                        let (v, g) = noise(p.seed ^ 191, [own[0] * 9.0 + own[1] * 9.0, own[1] * 40.0 + own[2] * 16.0, own[2] * 8.0]);
                        let g = add(add(mul(ways[0], g[0] * 0.3), mul(ways[1], g[1])), mul(ways[2], g[2] * 0.4));
                        n = unit(sub(n, mul(sub(g, mul(n, dot(g, n))), 0.62 * k)));
                        deep *= 1.0 - 0.55 * k * (0.58 - v).max(0.0) * 1.6;
                    }
                }
            }
            let patches = p.c2 != p.c || p.c3 != p.c;
            if patches {
                // Large patches with small ones over their edges, and a few dark twigs.
                let (w, _) = noise(p.seed ^ 3, mul(own, 31.0));
                let bends = [own[0] + 0.02 * (w - 0.5), own[1] + 0.03 * (w - 0.5), own[2] + 0.02 * (w - 0.5)];
                let part = |seed: u32, by: f32, from: f32| { let (v, _) = noise(p.seed ^ seed, [bends[0] * by, bends[1] * by * 1.5, bends[2] * by]); step(from - 0.03, from + 0.03, v) };
                let (a, b) = (part(5, 8.5, 0.52), part(9, 15.0, 0.6));
                let sharp = shows(0.07);
                let mean = lerp(lerp(p.c, p.c2, 0.42), p.c3, 0.2);
                let d = part(21, 27.0, 0.69) * shows(0.04);
                c = lerp(mean, mul(lerp(lerp(p.c, p.c2, a), p.c3, b), 1.0 - 0.5 * d), sharp.max(0.35));
            }
            // The seam down the outer side, with a stitch on each side of it.
            if let Shape::Limb { ra, .. } = s.shape {
                if h.p[0] > ra * 0.4 && shows(0.007) > 0.05 {
                    let off = h.p[2].abs();
                    let stitch = if (off - 0.005).abs() < 0.0008 && (own[1] * 160.0).fract().abs() < 0.6 { 0.22 * shows(0.003) } else { 0.0 };
                    deep *= 1.0 - 0.4 * step(0.0022, 0.0006, off) * shows(0.007) - stitch;
                }
            }
            // The weave, and the dust of where he has been.
            let (w, _) = if shows(0.01) > 0.05 { noise(p.seed ^ 77, mul(own, 260.0)) } else { (0.5, [0.0; 3]) };
            let (v, _) = noise(p.seed ^ 83, mul(own, 11.0));
            let dust = (step(0.62, 0.05, at[1]) * 0.42 + 0.10) * step(0.35, 0.75, v);
            let c = lerp(mul(c, deep * (0.97 + 0.12 * (w - 0.5) * shows(0.01) + 0.14 * (v - 0.5))), mul(DUST, 0.8 * deep), dust);
            (c, n, 0.0)
        }
        Kind::Nylon | Kind::Molle => {
            let (v, n) = wave(1, [13.0, 13.0, 13.0], 0.12 * shows(0.06), n);
            let off = edge(s, h);
            let mut c = mul(p.c, 0.9 + 0.2 * v);
            // A rim sewn round it: darker in the seam, lighter on its roll.
            let rim = shows(0.014);
            if off < 0.02 && rim > 0.02 {
                let seam = step(0.0016, 0.0, (off - 0.009).abs());
                let roll = step(0.007, 0.002, off);
                let dashes = if (own[0] * 150.0 + own[1] * 150.0 + own[2] * 150.0).rem_euclid(1.0) < 0.55 { 1.0 } else { 0.4 };
                c = mul(c, 1.0 - 0.34 * seam * dashes * rim + 0.16 * roll * rim);
            }
            if p.kind == Kind::Molle && shows(0.03) > 0.02 {
                // Bands an inch high, an inch apart, sewn down every inch and a half.
                let row = (own[1] / 0.0254 * 0.5).rem_euclid(1.0);
                let hole = (own[0] / 0.038).rem_euclid(1.0);
                let band = row < 0.5;
                let under = step(0.16, 0.0, if band { 0.5 - row } else { row - 0.5 });
                let tack = step(0.07, 0.02, (hole - 0.5).abs());
                let k = if band { 1.10 - 0.25 * tack } else { 0.80 - 0.28 * under };
                c = mul(c, 1.0 + (k - 1.0) * shows(0.03));
            }
            let (w, _) = if shows(0.006) > 0.05 { noise(p.seed ^ 77, mul(own, 420.0)) } else { (0.5, [0.0; 3]) };
            c = mul(c, 1.0 + 0.16 * (w - 0.5) * shows(0.006));
            (lerp(c, DUST, 0.05 + 0.16 * step(0.5, 0.8, v)), n, 0.03)
        }
        Kind::Steel | Kind::Rail | Kind::Brass => {
            let (v, n) = wave(1, [46.0, 46.0, 30.0], 0.05 * shows(0.03), n);
            let off = edge(s, h);
            let mut c = mul(p.c, 0.88 + 0.24 * v);
            let mut gloss = if p.kind == Kind::Brass { 0.75 } else { 0.42 - 0.12 * v };
            if p.kind == Kind::Rail && shows(0.016) > 0.0 {
                let t = (own[2] / 0.0102).rem_euclid(1.0);
                let gap = step(0.46, 0.38, t) * step(0.0, 0.08, t);
                c = mul(c, 1.0 - 0.72 * gap * shows(0.016));
                gloss *= 1.0 - 0.8 * gap * shows(0.016);
            }
            if p.kind != Kind::Brass {
                // Where hands and slings rub it the black has gone.
                let worn = step(0.0005 + 0.0016 * v * v, 0.0, off) * shows(0.0034) * 0.55;
                let (w, _) = if shows(0.006) > 0.05 { noise(p.seed ^ 13, [own[0] * 330.0, own[1] * 330.0, own[2] * 17.0]) } else { (0.0, [0.0; 3]) };
                let scratch = step(0.86, 0.94, w) * step(0.45, 0.7, v) * 0.4 * shows(0.004);
                let bare = (worn + scratch).min(0.85);
                c = lerp(c, p.c2, bare);
                gloss += 0.25 * bare;
                let dust = 0.10 * step(0.4, 0.75, 1.0 - v) * (0.5 + 0.5 * n[1].max(0.0));
                c = lerp(c, DUST, dust);
                gloss *= 1.0 - 2.0 * dust;
            }
            (c, n, gloss)
        }
        Kind::Poly | Kind::Grip => {
            let (v, mut n) = wave(1, [26.0; 3], 0.04 * shows(0.03), n);
            let mut c = mul(p.c, 0.92 + 0.16 * v);
            if p.kind == Kind::Grip && shows(0.005) > 0.02 {
                // Small squares standing out of it.
                let q = [0, 1, 2].map(|k| (own[k] / 0.0032).rem_euclid(1.0) - 0.5);
                let side = (0..3).max_by(|a, b| h.n[*a].abs().total_cmp(&h.n[*b].abs())).unwrap_or(0);
                let cut = q[(side + 1) % 3].abs().max(q[(side + 2) % 3].abs());
                c = mul(c, 1.0 + (0.55 * step(0.46, 0.34, cut) + 0.55 - 1.0) * shows(0.005));
            } else if shows(0.003) > 0.05 {
                let (w, bent) = wave(7, [900.0; 3], 0.07 * shows(0.003), n);
                (c, n) = (mul(c, 1.0 + 0.1 * (w - 0.5)), bent);
            }
            let worn = step(0.0012, 0.0, edge(s, h)) * shows(0.006);
            c = lerp(c, [grey(c) * 1.5 + 14.0; 3], 0.5 * worn);
            (lerp(c, DUST, 0.07 * step(0.45, 0.8, 1.0 - v)), n, 0.13 + 0.08 * worn)
        }
        Kind::Timber => {
            // Years as bands that wander, pores as fine dark strokes, and oil and hands that have darkened it.
            let (w, _) = noise(p.seed ^ 2, [own[0] * 14.0, own[1] * 14.0, own[2] * 3.2]);
            let years = ((own[1] * 120.0 + own[0] * 46.0 + 7.0 * w) * 0.9).sin() * 0.5 + 0.5;
            let (pore, n) = if shows(0.006) > 0.05 { wave(4, [620.0, 620.0, 34.0], 0.05 * shows(0.006), n) } else { (0.5, n) };
            let (v, _) = noise(p.seed ^ 6, mul(own, 17.0));
            let k = 1.0 + (0.30 * (years - 0.5) * shows(0.02)) - 0.20 * step(0.62, 0.85, pore) * shows(0.004) + 0.24 * (v - 0.5);
            let worn = step(0.0018, 0.0, edge(s, h)) * shows(0.008);
            let c = mul(p.c, k);
            (lerp(lerp(c, mul(c, 0.55), 0.5 * step(0.62, 0.86, v)), [grey(c) * 1.5, grey(c) * 1.2, grey(c) * 0.85], 0.45 * worn), n, 0.26)
        }
        Kind::Tread => {
            let t = (own[1] / 0.007).rem_euclid(1.0);
            let cut = step(0.42, 0.3, (t - 0.5).abs() * 2.0) * shows(0.011);
            let (v, n) = wave(1, [30.0; 3], 0.05 * shows(0.03), n);
            (lerp(mul(p.c, (0.9 + 0.2 * v) * (1.0 - 0.5 * cut)), DUST, 0.16 + 0.4 * step(0.07, 0.0, at[1]) * v), n, 0.04)
        }
        Kind::Hide => {
            let (v, n) = wave(1, [38.0, 60.0, 38.0], 0.16 * shows(0.02), n);
            let (w, _) = noise(p.seed ^ 11, mul(own, 14.0));
            let c = mul(p.c, 0.84 + 0.18 * v + 0.16 * w);
            let dust = (0.10 + 0.45 * step(0.16, 0.02, at[1])) * step(0.3, 0.7, w);
            (lerp(c, DUST, dust), n, 0.16 * (1.0 - dust))
        }
        Kind::Mitt => {
            let (v, n) = wave(1, [70.0, 110.0, 70.0], 0.20 * shows(0.010), n);
            let (mut n, mut deep) = (n, 0.86 + 0.22 * v);
            if let Shape::Limb { high, ra, .. } = s.shape {
                // Wrinkles lie across it where it bends: at both ends of every piece.
                let near = (step(0.011, 0.002, h.p[1]) + step(0.011, 0.002, high - h.p[1])).min(1.0) * shows(0.005);
                if near > 0.02 {
                    let (w, g) = noise(p.seed ^ 19, [own[0] * 60.0, own[1] * 520.0, own[2] * 60.0]);
                    let lean = mul(ways[1], g[1]);
                    n = unit(sub(n, mul(sub(lean, mul(n, dot(lean, n))), 0.22 * near)));
                    deep *= 1.0 - 0.34 * near * (0.7 - w).max(0.0) - 0.16 * near;
                }
                // The seam along its side.
                let seam = step(0.0011, 0.0003, h.p[2].abs()) * shows(0.003);
                if h.p[0].abs() > ra * 0.3 {
                    deep *= 1.0 - 0.38 * seam * if (own[1] * 420.0).rem_euclid(1.0) < 0.6 { 1.0 } else { 0.5 };
                }
            }
            let (w, _) = if shows(0.004) > 0.05 { noise(p.seed ^ 77, mul(own, 620.0)) } else { (0.5, [0.0; 3]) };
            let (stain, _) = noise(p.seed ^ 5, mul(own, 42.0));
            let c = mul(p.c, deep * (0.94 + 0.16 * (w - 0.5)) * (1.0 - 0.30 * step(0.55, 0.85, stain)));
            (lerp(c, DUST, 0.10 * step(0.3, 0.1, stain)), n, 0.07)
        }
        Kind::Strands => {
            // Locks as broad as a finger, and in them hairs, finer than one sees from two steps away.
            let (v, n) = wave(1, [46.0, 20.0, 15.0], 0.24 * shows(0.03), n);
            let (w, n) = if shows(0.006) > 0.05 { wave(8, [420.0, 120.0, 70.0], 0.10 * shows(0.006), n) } else { (0.5, n) };
            let k = 0.84 + 0.26 * (v - 0.5) * shows(0.03) + 0.42 * (w - 0.5) * shows(0.006) + 0.10;
            (lerp(mul(p.c, k), [grey(p.c) * k; 3], 0.16), n, 0.10)
        }
        Kind::Lens => {
            // Dark in its middle, with the colour of its coat toward the rim.
            let r = h.p[0].hypot(h.p[2]).min(1.0);
            (lerp(p.c, p.c2, 0.25 + 0.55 * r * r), n, 1.0)
        }
        Kind::Print => {
            // A frame, a broad word, and lines too small to be read.
            let side = (0..3).max_by(|a, b| h.n[*a].abs().total_cmp(&h.n[*b].abs())).unwrap_or(0);
            let (u, v) = match (&s.shape, side) {
                (Shape::Drum, _) => (h.p[0].atan2(h.p[2]) * s.long[0], own[1]),
                (_, 0) => (own[2], own[1]),
                (_, 1) => (own[0], own[2]),
                _ => (own[0], own[1]),
            };
            let high = if side == 1 { s.long[2] } else { s.long[1] };
            let line = (v + high) / 0.009;
            let (row, up) = (line.floor(), line.rem_euclid(1.0));
            let wide = ((high * 2.0 / 0.009).floor() - 2.0).max(0.0);
            // One letter of the word is as wide as two of the lines.
            let big = row >= wide - 1.0 && wide > 2.0;
            let each = if big { 0.0115 } else { 0.0042 };
            let (k, in_it) = ((u / each).floor(), (u / each).rem_euclid(1.0));
            let (ink, _) = noise(p.seed ^ 5, [k * 7.31 + 0.5, if big { 0.5 } else { row * 3.7 + 0.5 }, 0.5]);
            let stroke = if big { in_it > 0.16 && in_it < 0.9 && !(in_it > 0.4 && in_it < 0.66 && (up - 0.5).abs() < 0.3 && ink > 0.4) } else { up > 0.25 && up < 0.8 && in_it > 0.2 && ink > 0.3 && row > 0.0 };
            let much = if !stroke { 0.0 } else if big { 1.0 } else { 0.72 };
            let (v, _) = noise(p.seed ^ 9, mul(own, 60.0));
            let seen = shows(if big { 0.012 } else { 0.0042 });
            (mul(lerp(p.c, p.c2, 0.28 + (much * 0.9 - 0.28) * seen), 0.92 + 0.14 * v), n, 0.05)
        }
        Kind::Enamel | Kind::Weathered => painted_steel(s, h, at, point, n),
        Kind::Band => {
            let (v, n) = wave(1, [24.0, 40.0, 24.0], 0.10 * shows(0.03), n);
            let strip = step(0.0115, 0.0095, (own[1] - s.along - s.long_of_limb() * 0.5).abs()) * shows(0.05);
            let seam = step(0.0016, 0.0005, (own[1] - s.along - 0.005).abs().min((own[1] - s.along - s.long_of_limb() + 0.005).abs())) * shows(0.008);
            (lerp(mul(p.c, (0.94 + 0.12 * v) * (1.0 - 0.3 * seam)), lerp(p.c, [236.0, 238.0, 236.0], 0.55), strip), n, 0.12)
        }
        _ => (p.c, n, 0.05),
    }
}

/// Paint on steel out of doors. Its marks go by the place in the thing, so that they run on from one of its solids to the next, and on a box also by how
/// near its edges a place is: there paint chips first and rust begins.
fn painted_steel(s: &Solid, h: &Hit, at: V, point: f32, n: V) -> (V, V, f32) {
    let p = &s.paint;
    let shows = |size: f32| 1.0 - step(size * 0.35, size * 1.1, point);
    let edge = if matches!(s.shape, Shape::Cube) {
        let a = h.p.map(f32::abs);
        let face = (0..3).max_by(|i, j| a[*i].total_cmp(&a[*j])).unwrap_or(0);
        (0..3).filter(|k| *k != face).map(|k| (1.0 - a[k]) * s.long[k]).fold(f32::MAX, f32::min)
    } else {
        1.0
    };
    let wave = |seed: u32, by: f32| noise(p.seed ^ seed, mul(at, by)).0;
    let broad = wave(11, 1.7);
    let fine = 0.5 + (wave(13, 21.0) - 0.5) * shows(0.05);
    // Mud is thrown up from below.
    let low = step(0.55, 0.05, at[1]) * (0.4 + 0.6 * broad);
    if p.kind == Kind::Enamel {
        let mut c = mul(p.c, 0.93 + 0.14 * broad);
        let chip = step(0.025, 0.004, edge) * step(0.64, 0.78, wave(15, 11.0)) * shows(0.02);
        c = lerp(c, [118.0, 104.0, 88.0], chip);
        // An edge catches the light: by it a rib is told from the wall it stands on.
        c = mul(c, 1.0 + 0.2 * step(0.022, 0.006, edge) * shows(0.012));
        c = lerp(c, [96.0, 84.0, 64.0], low * 0.4);
        if n[1] > 0.8 {
            c = lerp(c, [132.0, 124.0, 106.0], 0.25 * fine);
        }
        return (c, n, 0.2 * (1.0 - low));
    }
    let mid = wave(17, 5.5);
    let much = 0.60 * broad + 0.40 * mid + 0.22 * step(0.10, 0.0, edge) + 0.12 * step(0.75, 0.2, at[1]) + 0.12 * (fine - 0.5);
    let rust = step(0.56, 0.68, much);
    // Where the paint lifts at the rim of the rust it shows its pale underside.
    let flake = step(0.50, 0.56, much) * (1.0 - step(0.56, 0.60, much)) * shows(0.03);
    let bare = step(0.64, 0.70, wave(19, 3.4)) * (1.0 - rust);
    let streak = noise(p.seed ^ 23, [at[0] * 24.0, at[1] * 1.7, at[2] * 24.0]).0;
    let run = step(0.62, 0.80, streak) * step(0.32, 0.52, much) * shows(0.04) * (1.0 - rust);
    let mut c = mul(p.c, 0.88 + 0.24 * mid);
    c = lerp(c, mul(p.c3, 0.85 + 0.3 * fine), bare);
    c = lerp(c, [166.0, 152.0, 130.0], flake * 0.55);
    let orange = mul(p.c2, 0.62 + 0.55 * wave(29, 9.0) + 0.35 * (fine - 0.5));
    c = lerp(c, orange, rust.max(run * 0.65));
    (c, n, 0.14 * (1.0 - rust))
}

/// The colour that comes to the eye from a hit on something drawn in detail: the sky lights it from above and the ground from below, cloth has a soft rim
/// against the light, and steel, oil and glass throw the sun back each in its own way.
#[allow(clippy::too_many_arguments)]
pub(super) fn lights(style: &Style, kind: Kind, c: V, n: V, gloss: f32, open: f32, shut: f32, to_eye: V) -> V {
    if kind as u8 >= Kind::Phosphate as u8 {
        return super::finish::lights(style, kind, c, n, gloss, open, shut, to_eye);
    }
    let sunny = dot(style.sun, n);
    // Cloth is rough: the light goes a little round it.
    let wraps = if matches!(kind, Kind::Steel | Kind::Rail | Kind::Brass | Kind::Lens) { 0.0 } else { 0.12 };
    let falls = ((sunny + wraps) / (1.0 + wraps)).max(0.0) * open;
    let above = 0.5 + 0.5 * n[1];
    let back = [0.50, 0.47, 0.36];
    let facing = dot(n, to_eye).clamp(0.0, 1.0);
    let rim = (1.0 - facing).powi(3);
    let fuzz = if wraps > 0.0 { 0.30 * rim * (0.35 + 0.65 * above) * shut } else { 0.0 };
    let mut out = [0, 1, 2].map(|k| {
        let (sun, sky) = (style.sunlight[k], style.skylight[k]);
        let day = sky * (0.66 + 0.46 * above) + back[k] * (1.0 - above) * (0.6 * sun + 0.5 * sky);
        c[k] * 1.12 * (sun * falls + day * shut) + 150.0 * sky * fuzz
    });
    if gloss > 0.0 {
        let half = unit(add(style.sun, to_eye));
        let (sharp, strong) = match kind { Kind::Lens => (420, 3.0), Kind::Brass => (46, 1.5), Kind::Steel | Kind::Rail => (26, 0.9), Kind::Timber => (34, 0.8), Kind::Poly | Kind::Grip => (11, 0.55), _ => (9, 0.4) };
        let glint = dot(n, half).max(0.0).powi(sharp) * open * gloss * strong;
        let flat = (1.0 - facing).powi(5);
        let to = sub(mul(n, 2.0 * dot(n, to_eye)), to_eye);
        let sky = lerp([70.0, 72.0, 58.0], lerp(style.sky[1], style.sky[0], to[1].clamp(0.0, 1.0)), step(-0.25, 0.2, to[1]));
        let mirrors = match kind { Kind::Lens => 0.10 + 0.8 * flat, Kind::Brass => 0.35 + 0.4 * flat, Kind::Steel | Kind::Rail => gloss * (0.24 + 0.9 * flat), _ => gloss * (0.06 + 0.7 * flat) } * shut;
        // Brass and glass give what they throw back their own colour.
        let tint = if matches!(kind, Kind::Brass | Kind::Lens) { let most = c[0].max(c[1]).max(c[2]).max(1.0); c.map(|v| v / most) } else { [1.0; 3] };
        out = [0, 1, 2].map(|k| out[k] * (1.0 - mirrors) + sky[k] * mirrors * tint[k] + 255.0 * glint * style.sunlight[k] * 1.3);
    }
    out
}
