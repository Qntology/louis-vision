//! What guns are finished with, for forms that are made (form.rs): phosphated and blued steel, light metal with a hard coat, moulded plastic, oiled wood.
//! Each is its own colour under the day and throws the sun, the sky and the ground back as rough as it is; its coat is gone at the edges where hands, slings
//! and the bolt rub it; oil and dust stay in its corners, where little of the sky comes. Marks that are finer than a point of the picture give way to their
//! mean. The numbers are assumed from how such things look in photographs.

use super::super::look::Style;
use super::solid::{add, dot, lerp, mul, noise, step, sub, unit, Hit, Kind, Solid, V};

const DUST: V = [138.0, 124.0, 100.0];

/// How a place shines, in the one number that goes from skin to light: how much of it is bare metal, how smooth it is, and how much of the sky it sees.
fn sheen(metal: f32, smooth: f32, sky: f32) -> f32 {
    let part = |v: f32, n: f32| (v.clamp(0.0, 1.0) * n).round();
    part(metal, 63.0) * 65536.0 + part(smooth, 255.0) * 256.0 + part(sky, 255.0)
}

fn of_sheen(v: f32) -> (f32, f32, f32) {
    let v = v as u32;
    ((v >> 16) as f32 / 63.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0)
}

/// As [`super::solid::skin`].
pub(super) fn skin(s: &Solid, h: &Hit, point: f32) -> (V, V, f32) {
    let paint = &s.paint;
    let p = h.p;
    let own = unit(h.n);
    let shows = |size: f32| 1.0 - step(size * 0.35, size * 1.1, point);
    let (sky, out) = s.air.as_ref().map_or((1.0, 0.0), |a| a.at(p, own));
    let n = s.normal(h);
    // The normal leant by the rise of soft noise of so many counts to a metre.
    let leant = |seed: u32, by: V, amp: f32| -> (f32, V) {
        let (v, g) = noise(paint.seed ^ seed, [p[0] * by[0], p[1] * by[1], p[2] * by[2]]);
        let g = add(add(mul(s.axes[0], g[0]), mul(s.axes[1], g[1])), mul(s.axes[2], g[2]));
        (v, unit(sub(n, mul(sub(g, mul(n, dot(g, n))), amp))))
    };
    let (soft, _) = noise(paint.seed ^ 1, mul(p, 34.0));
    let (patch, _) = noise(paint.seed ^ 2, mul(p, 105.0));
    let low = (-out - 0.10).max(0.0);
    // Dust in corners and a film of it on what looks up.
    let dusty = ((0.50 * low).min(0.34) + 0.07 * own[1].max(0.0)) * step(0.25, 0.75, 0.6 * soft + 0.4 * patch);
    match paint.kind {
        Kind::Phosphate | Kind::Anodised | Kind::Blued | Kind::Bright => {
            let (coat, smooth, metal, grain) = match paint.kind {
                Kind::Phosphate => (0.95, 0.40, 0.10, 0.07),
                Kind::Anodised => (0.80, 0.48, 0.06, 0.035),
                Kind::Blued => (0.90, 0.56, 0.26, 0.03),
                _ => (0.0, 0.70, 0.90, 0.02),
            };
            let (fine, mut n) = if shows(0.0011) > 0.20 { leant(3, [1500.0, 1500.0, if paint.kind == Kind::Bright { 120.0 } else { 1500.0 }], grain * shows(0.0011)) } else { (0.5, n) };
            if paint.kind == Kind::Blued && shows(0.02) > 0.05 {
                // Pressed sheet is never quite flat.
                n = unit(add(n, mul(sub(leant(9, [46.0; 3], 0.045 * shows(0.02)).1, n), 1.0)));
            }
            let mut c = mul(paint.c, 0.90 + 0.14 * soft + 0.10 * (patch - 0.5) + 0.12 * (fine - 0.5) * shows(0.0011));
            let mut smooth = smooth + 0.10 * (soft - 0.5) + 0.06 * (patch - 0.5);
            let mut metal = metal;
            if coat > 0.0 {
                // The coat has gone on broken edges in flakes, and thinned on whatever stands out.
                let (flake, _) = if h.worn > 0.0 || out > 0.5 { noise(paint.seed ^ 5, [p[0] * 420.0, p[1] * 420.0, p[2] * 170.0]) } else { (0.5, [0.0; 3]) };
                let rubbed = h.worn * step(0.30, 0.72, 0.55 * flake + 0.45 * soft + 0.10) * shows(0.0016) * 0.72;
                let thin = step(0.50, 0.95, out) * step(0.45, 0.80, 0.5 * patch + 0.5 * flake) * 0.26;
                // Long fine scratches, few and along it.
                let scratch = if shows(0.0022) > 0.05 && soft > 0.5 { let (w, _) = noise(paint.seed ^ 13, [p[0] * 900.0 + p[2] * 60.0, p[1] * 900.0 + p[2] * 90.0, p[2] * 26.0]); step(0.90, 0.97, w) * step(0.50, 0.72, soft) * 0.34 * shows(0.0022) } else { 0.0 };
                let bare = ((rubbed + thin).min(0.75) * paint.rubbed() + scratch).min(0.85);
                c = lerp(c, paint.c2, bare);
                metal += (0.85 - metal) * bare;
                smooth += 0.16 * bare + 0.07 * step(0.1, 0.5, out);
            }
            // An edge that is narrower than a point throws the sun every way a point can hold: dull, or it would glitter.
            smooth -= 0.34 * h.worn * (1.0 - shows(0.0016));
            let wet = (low * 1.2).min(0.45);
            c = lerp(mul(c, 1.0 - 0.45 * wet), DUST, dusty);
            (c, n, sheen(metal * (1.0 - dusty), smooth - 0.5 * dusty, sky))
        }
        Kind::Moulded | Kind::Stipple => {
            let (mut c, mut smooth, mut n) = (mul(paint.c, 0.95 + 0.08 * soft + 0.05 * (patch - 0.5)), 0.42, n);
            if shows(0.0013) > 0.25 {
                // The skin of the mould, like fine sand.
                let (w, bent) = leant(7, [1050.0; 3], 0.06 * shows(0.0013));
                (c, n) = (mul(c, 1.0 + 0.10 * (w - 0.5)), bent);
            }
            if paint.kind == Kind::Stipple && own[0].abs() > 0.35 {
                // Small points burnt or cut into it, in rows that run aslant.
                let (a, b) = ((p[1] + p[2]) / 0.0021, (p[1] - p[2]) / 0.0021);
                let (u, v) = (a.rem_euclid(1.0) - 0.5, b.rem_euclid(1.0) - 0.5);
                let r = u.hypot(v) * 2.0;
                let k = shows(0.0009);
                let side = add(mul(s.axes[1], u + v), mul(s.axes[2], u - v));
                n = unit(add(n, mul(side, 0.9 * k * step(1.2, 0.5, r) * r)));
                c = mul(c, 1.0 - k * 0.34 * step(0.55, 1.05, r) - 0.12 * (1.0 - k) + 0.06 * k);
                smooth -= 0.06;
            }
            let worn = (h.worn * 0.5 * shows(0.005) + 0.5 * step(0.30, 0.8, out)) * step(0.3, 0.7, patch);
            c = lerp(c, [c[0] * 1.35 + 12.0, c[1] * 1.35 + 12.0, c[2] * 1.35 + 12.0], 0.55 * worn);
            smooth += 0.10 * worn;
            (lerp(mul(c, 1.0 - 0.3 * low.min(1.0)), DUST, dusty * 1.25), n, sheen(0.0, smooth - 0.5 * dusty, sky))
        }
        Kind::Oiled => {
            // Cut out of a trunk that lies nearly along it: the years are wide tubes about a middle beside it, which wander a little, and where the cut brushes
            // one it draws a long tongue. Pores are short fine strokes.
            let (sin, cos) = paint.c2[0].sin_cos();
            let q = [p[0], p[1] * cos - p[2] * sin, p[2] * cos + p[1] * sin];
            let (w, _) = noise(paint.seed ^ 2, [q[0] * 15.0, q[1] * 15.0, q[2] * 5.0]);
            let (w2, _) = noise(paint.seed ^ 4, [q[0] * 70.0, q[1] * 70.0, q[2] * 9.0]);
            let lean = (paint.seed % 7) as f32 * 0.012 - 0.03;
            let ring = ((q[0] - 0.034).hypot(q[1] + 0.052 + lean * q[2] + 0.022 * (w - 0.5)) * 190.0 + 0.5 * w2).rem_euclid(1.0);
            let late = step(0.15, 0.85, ring) * step(1.0, 0.92, ring);
            let (pore, n) = if shows(0.0016) > 0.20 { noise_along(paint.seed ^ 6, q, n, shows(0.0016)) } else { (0.5, n) };
            let k = 1.0 - 0.20 * (late - 0.42) * shows(0.007) - 0.15 * step(0.60, 0.88, pore) * shows(0.0024) + 0.16 * (soft - 0.5) + 0.14 * (w - 0.5) + 0.05 * (w2 - 0.5);
            let mut c = mul(paint.c, k);
            // Hands have darkened it, knocks have left dents that are pale or black.
            c = lerp(c, [c[0] * 0.62, c[1] * 0.54, c[2] * 0.48], 0.45 * step(0.55, 0.90, soft));
            let (knock, _) = noise(paint.seed ^ 8, [p[0] * 150.0, p[1] * 150.0, p[2] * 60.0]);
            let knock = step(0.90, 0.95, knock) * shows(0.005) * 0.5;
            c = mul(c, 1.0 - 0.45 * knock);
            let worn = (h.worn * shows(0.006) * 0.6 + step(0.30, 0.9, out) * 0.5) * step(0.35, 0.7, patch);
            c = lerp(c, [c[0] * 1.25 + 24.0, c[1] * 1.22 + 18.0, c[2] * 1.15 + 10.0], 0.5 * worn);
            (lerp(mul(c, 1.0 - 0.4 * low.min(1.0)), mul(DUST, 0.7), dusty * 0.6), n, sheen(0.0, 0.58 + 0.16 * (soft - 0.5) - 0.2 * knock - 0.12 * worn, sky))
        }
        Kind::Woven => {
            // Patches of its colours over one another, threads thicker every few millimetres, a sewn line, dust where it is rubbed.
            let mut c = paint.c;
            if paint.c2 != paint.c || paint.c3 != paint.c {
                let (w, _) = noise(paint.seed ^ 3, mul(p, 31.0));
                let q = [p[0] + 0.02 * (w - 0.5), p[1] + 0.03 * (w - 0.5), p[2] + 0.02 * (w - 0.5)];
                let part = |seed: u32, by: f32, from: f32| { let (v, _) = noise(paint.seed ^ seed, [q[0] * by, q[1] * by * 1.5, q[2] * by]); step(from - 0.03, from + 0.03, v) };
                c = mul(lerp(lerp(c, paint.c2, part(5, 8.5, 0.52)), paint.c3, part(9, 15.0, 0.6)), 1.0 - 0.45 * part(21, 27.0, 0.69));
            }
            let (along, round) = (p[1], p[0].atan2(p[2]) * 0.046);
            let (line, thread) = (shows(0.0020), shows(0.0006));
            let rib = |v: f32| step(0.00085, 0.00025, ((v / 0.0052).rem_euclid(1.0) - 0.5).abs() * 0.0052);
            let weave = ((along * 7400.0).sin() * (round * 7400.0).sin()) * thread;
            let k = 0.84 + 0.055 * line * rib(along).max(rib(round)) + 0.10 * weave + 0.16 * (soft - 0.5) + 0.10 * (patch - 0.5);
            let stitch = h.worn * shows(0.005) * (0.55 + 0.45 * step(0.35, 0.5, (along * 330.0).rem_euclid(1.0)));
            let worn = step(0.22, 0.7, out) * 0.16;
            let c = lerp(mul(c, k * (1.0 - 0.42 * stitch) * (1.0 - 0.35 * low.min(1.0))), lerp(c, [176.0, 168.0, 150.0], 0.5), worn);
            (lerp(c, DUST, dusty * 0.9), n, sheen(0.0, 0.10, sky))
        }
        Kind::Glove => {
            let (fine, n) = if shows(0.0017) > 0.20 { leant(3, [520.0; 3], 0.05 * shows(0.0017)) } else { (0.5, n) };
            let stitch = h.worn * shows(0.005);
            let dash = 0.5 + 0.5 * step(0.3, 0.5, ((p[0] + p[1] + p[2]) * 380.0).rem_euclid(1.0));
            let worn = step(0.20, 0.75, out) * (0.35 + 0.65 * patch);
            let c = mul(paint.c, (0.90 + 0.20 * soft + 0.16 * (fine - 0.5) + 0.12 * (patch - 0.5)) * (1.0 - 0.55 * stitch * dash) * (1.0 - 0.45 * low.min(1.0)));
            (lerp(lerp(c, [c[0] * 1.35 + 14.0, c[1] * 1.33 + 12.0, c[2] * 1.28 + 10.0], 0.45 * worn), DUST, dusty * 1.1), n, sheen(0.0, 0.34 + 0.12 * worn, sky))
        }
        Kind::Pad => (lerp(mul(paint.c, 0.92 + 0.16 * patch), DUST, 0.05 + dusty), n, sheen(0.0, 0.22, sky)),
        Kind::Glassy => {
            // A lens bulges more than its form does, so that it mirrors the sky above and the ground below.
            let along = unit(s.axes[2]);
            let round = sub(n, mul(along, dot(n, along)));
            (paint.c, if dot(round, round) < 0.5 { unit(add(n, mul(round, 5.0))) } else { n }, sheen(0.0, 1.0, sky.max(0.6)))
        }
        // The dark of a hole.
        _ => (mul(paint.c, 0.9 + 0.2 * patch), n, sheen(0.0, 0.15, sky * 0.6)),
    }
}

/// Fine strokes along the grain, and the normal leant by them: too fine for more than a hint.
fn noise_along(seed: u32, q: V, n: V, much: f32) -> (f32, V) {
    let (v, g) = noise(seed, [q[0] * 950.0, q[1] * 950.0, q[2] * 42.0]);
    (v, unit(sub(n, mul(sub(g, mul(n, dot(g, n))), 0.025 * much))))
}

/// What the sky and the ground are from here in one way, seen in something so rough (0: a mirror).
fn about(style: &Style, to: V, rough: f32) -> V {
    let wide = 0.10 + 0.85 * rough;
    let high = lerp(style.sky[1], style.sky[0], (to[1] * (1.0 - 0.5 * rough) + 0.15 * rough).clamp(0.0, 1.0));
    lerp([62.0, 62.0, 50.0], high, step(-wide, wide, to[1]))
}

/// The colour that comes to the eye, as [`super::solid::lights`].
#[allow(clippy::too_many_arguments)]
pub(super) fn lights(style: &Style, paint: Kind, c: V, n: V, gloss: f32, open: f32, shut: f32, to_eye: V) -> V {
    let (metal, smooth, sky) = of_sheen(gloss);
    let glass = paint == Kind::Glassy;
    let rough = (1.0 - smooth).clamp(0.02, 1.0);
    let sky = sky * shut;
    let facing = dot(n, to_eye).clamp(0.02, 1.0);
    let sunny = dot(n, style.sun).max(0.0);
    let above = 0.5 + 0.5 * n[1];
    // Coats throw back a twentieth and bare metal its own colour, and everything more at a flat angle.
    let first = if glass { [0.03; 3] } else { [0, 1, 2].map(|k| 0.060 + (c[k] / 255.0 * 0.95 - 0.060) * metal) };
    let back = sub(mul(n, 2.0 * dot(n, to_eye)), to_eye);
    let env = about(style, back, rough);
    // Of what comes at a flat angle a rough skin throws less.
    let flat = (1.0 - facing).powi(5) * (1.0 - 0.72 * rough);
    // A corner that sees little of the sky throws little of it back.
    let clear = (sky * sky * 1.05).min(1.0) * if n[1] < -0.2 { 0.85 } else { 1.0 };
    let half = unit(add(style.sun, to_eye));
    let (nh, vh) = (dot(n, half).max(0.0), dot(to_eye, half).clamp(0.0, 1.0));
    let a2 = (rough * rough).max(0.02).powi(2);
    let lobe = a2 / (nh * nh * (a2 - 1.0) + 1.0).powi(2);
    let k = rough * rough / 2.0 + 0.02;
    let hides = 0.25 / ((sunny * (1.0 - k) + k) * (facing * (1.0 - k) + k));
    let brushed = (1.0 - vh).powi(5);
    // The fibres of cloth stand out of it and catch the light at its rim.
    let fuzz = if paint == Kind::Woven { 0.16 * (1.0 - facing).powi(3) * (0.35 + 0.65 * above) * sky } else { 0.0 };
    [0, 1, 2].map(|i| {
        let (sun, day) = (style.sunlight[i], style.skylight[i]);
        let ground = [0.50, 0.47, 0.36][i];
        let falls = sun * sunny * open;
        let fill = day * (0.52 + 0.56 * above) + ground * (1.0 - above) * (0.58 * sun + 0.50 * day);
        let own = c[i] * 1.12 * (falls + fill * sky) * (1.0 - metal);
        let mirrors = first[i] + (1.0 - first[i]) * flat;
        let glint = (lobe * hides * (first[i] + (1.0 - first[i]) * brushed)).min(6.0) * falls * 285.0;
        if glass {
            // The coat gives back its own colour, more of it toward the rim.
            return c[i] * 0.13 + env[i] * ((0.13 + 0.22 * (1.0 - facing)) * c[i] / 90.0 + 1.3 * mirrors) * clear + glint;
        }
        own * (1.0 - mirrors) + 150.0 * day * fuzz + env[i] * mirrors * clear + glint
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_number_keeps_all_three() {
        for (a, b, c) in [(0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (0.5, 0.25, 0.75), (0.1, 0.9, 0.3)] {
            let (x, y, z) = of_sheen(sheen(a, b, c));
            assert!((x - a).abs() < 0.01 && (y - b).abs() < 0.003 && (z - c).abs() < 0.003);
        }
    }

    #[test]
    fn no_finish_is_black_in_the_shade_or_burns_out_in_the_sky() {
        let style = Style::of(3, false);
        for kind in [Kind::Phosphate, Kind::Anodised, Kind::Moulded, Kind::Oiled] {
            for n in [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, -0.3, 0.95]] {
                let c = lights(&style, kind, [48.0; 3], unit(n), sheen(0.1, 0.45, 0.8), 0.0, 1.0, unit([0.6, 0.3, 0.7]));
                assert!(c.iter().all(|v| *v > 9.0 && *v < 140.0), "{kind:?} {n:?} {c:?}");
            }
        }
    }
}
