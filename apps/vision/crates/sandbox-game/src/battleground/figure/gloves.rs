//! Hands in gloves and the sleeve over a forearm as soft forms (form.rs): bones with flesh about them that runs from one into the next, knuckles, a web between
//! thumb and finger, leather that wrinkles where it bends, pads over the knuckles and a strap; cloth that lies in folds from the elbow on and gathers before
//! a cuff. About a gun a hand always lies alike, so each is made once, in the frame of the gun; the others about the palm. Every measure is assumed from a
//! hand of about 19 cm.

use std::sync::{Arc, OnceLock};

use super::form::{Air, Airs, Form, Work};
use super::solid::{add, cross, dot, len, lerp, mul, noise, step, sub, unit, V};

/// A bone with what is about it at its two ends.
#[derive(Clone, Copy)]
struct Bone {
    a: V,
    b: V,
    ra: f32,
    rb: f32,
}

fn bone(a: V, b: V, ra: f32, rb: f32) -> Bone {
    Bone { a, b, ra, rb }
}

impl Bone {
    /// How far a place is from its skin, and from its middle line.
    fn far(&self, p: V) -> (f32, V) {
        let (u, v) = (sub(self.b, self.a), sub(p, self.a));
        let t = (dot(u, v) / dot(u, u).max(1e-9)).clamp(0.0, 1.0);
        let off = sub(v, mul(u, t));
        (len(off) - self.ra - (self.rb - self.ra) * t, off)
    }
}

/// The nearer of two, running into one another over `k`.
fn melt(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

struct Hand {
    /// The palm, the back of it and the wrist.
    palm: Vec<Bone>,
    /// Thumb last. Three bones each, from the knuckle out.
    fingers: Vec<[Bone; 3]>,
    /// The way of the wrist, for its strap.
    wrist: (V, V),
    /// Out of the back of the hand.
    back: V,
}

impl Hand {
    /// Fingers by their joints and how thick they are there.
    fn finger(j: [V; 4], r: [f32; 4]) -> [Bone; 3] {
        [0, 1, 2].map(|k| bone(j[k], j[k + 1], r[k], r[k + 1]))
    }

    fn far(&self, p: V) -> f32 {
        let palm = self.palm.iter().map(|b| b.far(p).0).fold(1.0, |a, b| melt(a, b, 0.008));
        let mut fingers = 1.0f32;
        let mut all = palm;
        for (n, f) in self.fingers.iter().enumerate() {
            let mut own = 1.0f32;
            for (k, b) in f.iter().enumerate() {
                let (far, _) = b.far(p);
                own = melt(own, far, 0.0035);
                // Joints are a little thicker than what is between them, and the glove lies in wrinkles over them.
                let d = sub(p, b.a);
                let square = dot(d, d);
                if k > 0 && square < 0.0005 {
                    let along = dot(d, unit(add(unit(sub(b.b, b.a)), unit(sub(f[k - 1].b, f[k - 1].a)))));
                    own = melt(own, square.sqrt() - b.ra - 0.0003, 0.003);
                    own += 0.00050 * (along * 1120.0).cos() * (-(along / 0.0050).powi(2)).exp();
                }
            }
            // Flesh runs into the palm, not into the next finger.
            fingers = melt(fingers, own, 0.0012);
            all = melt(all, own, if n + 1 == self.fingers.len() { 0.012 } else { 0.006 });
        }
        let all = all.min(fingers);
        if all.abs() > 0.006 {
            return all;
        }
        // Leather is never quite smooth over a hand.
        // Where a hand closes it is pushed together in long creases, most of them where the palm bends and at the wrist.
        let crease = |seed: u32, by: f32| { let v = noise(seed, [p[0] * by, p[1] * by * 0.55, p[2] * by]).0; (1.0 - (2.0 * v - 1.0).abs() * 4.0).max(0.0) };
        let wrist = { let d = sub(p, self.wrist.0); let along = dot(d, self.wrist.1); (-((along - 0.022) / 0.014).powi(2)).exp() * (along * 900.0 + 5.0 * noise(7, mul(p, 45.0)).0).cos() };
        all + 0.0016 * (noise(3, mul(p, 60.0)).0 - 0.5) + 0.0010 * crease(5, 62.0) + 0.0006 * crease(9, 120.0) + 0.0008 * wrist
    }

    /// The seam along both sides of every finger.
    fn seam(&self, p: V) -> f32 {
        // Where the thumb is set in, a seam runs round it.
        let thumb = self.fingers[self.fingers.len() - 1];
        let palm = self.palm.iter().map(|b| b.far(p).0).fold(1.0f32, f32::min);
        let mut most = step(0.0022, 0.0005, (thumb[0].far(p).0 - palm - 0.002).abs()) * step(0.010, 0.006, palm.abs());
        for f in &self.fingers {
            let flat = unit(cross(sub(f[0].b, f[0].a), sub(f[2].b, f[2].a)));
            for b in f {
                let (far, off) = b.far(p);
                if far.abs() < 0.003 {
                    let side = dot(off, flat).abs();
                    let up = (dot(off, off) - side * side).max(0.0).sqrt();
                    most = most.max(step(0.0019, 0.0004, up) * step(0.3, 0.6, side / b.ra));
                }
            }
        }
        most
    }

    /// Pads over the knuckles and the first bones, and the strap about the wrist.
    fn pads(&self, p: V, hand: f32) -> f32 {
        let mut all = 1.0f32;
        for f in &self.fingers[..self.fingers.len() - 1] {
            let d = sub(p, add(f[0].a, mul(self.back, 0.006)));
            all = all.min((hand - 0.0026).max(len(d) - 0.0098));
            let m = sub(p, add(lerp(f[0].a, f[0].b, 0.62), mul(self.back, 0.004)));
            all = all.min((hand - 0.0017).max(len(m) - 0.0074));
        }
        let d = sub(p, self.wrist.0);
        all.min((hand - 0.0022).max(dot(d, self.wrist.1).abs() - 0.0105))
    }

    fn made(&self) -> Soft {
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for b in self.palm.iter().chain(self.fingers.iter().flatten()) {
            for (p, r) in [(b.a, b.ra), (b.b, b.rb)] {
                for k in 0..3 {
                    (lo[k], hi[k]) = (lo[k].min(p[k] - r - 0.008), hi[k].max(p[k] + r + 0.008));
                }
            }
        }
        let (mut skin, mut pads) = (Work::default(), Work::default());
        skin.grown(lo, hi, 0.0027, &|p| self.far(p), &|p| self.seam(p));
        pads.grown(lo, hi, 0.0023, &|p| self.pads(p, self.far(p)), &|_| 0.0);
        Soft::of(vec![skin.done(), pads.done()])
    }
}

/// Forms that belong together, the main one first, and the air about them.
pub struct Soft {
    pub forms: Vec<Arc<Form>>,
    pub air: Arc<Air>,
}

impl Soft {
    fn of(forms: Vec<Form>) -> Self {
        let air = Arc::new(Air::about(forms.iter()));
        Soft { forms: forms.into_iter().map(Arc::new).collect(), air }
    }

    pub fn airs(&self) -> Arc<Airs> {
        Arc::new(Airs { all: vec![(self.air.clone(), [0.0; 3])] })
    }
}

/// The right hand about the grip, its first finger along the gun and not on the trigger, in the frame of the gun.
pub fn at_the_grip() -> &'static Soft {
    static ONE: OnceLock<Soft> = OnceLock::new();
    ONE.get_or_init(|| {
        let wrist: V = [0.021, -0.092, -0.118];
        // The grip leans back, and the fingers lie one below the other along it.
        let low = |y: f32| (y + 0.060) * 0.36;
        let curled = |y: f32, r: f32| Hand::finger([[0.0330, y + 0.006, -0.050 + low(y)], [0.0262, y, -0.011 + low(y)], [0.0070, y - 0.001, 0.0040 + low(y)], [-0.0172, y - 0.001, -0.0040 + low(y)]], [r * 1.08, r, r * 0.95, r * 0.82]);
        let fingers = vec![
            Hand::finger([[0.0320, -0.0450, -0.0500], [0.0280, -0.0270, -0.0060], [0.0230, -0.0178, 0.0200], [0.0198, -0.0155, 0.0420]], [0.0112, 0.0100, 0.0092, 0.0080]),
            curled(-0.0655, 0.0102), curled(-0.0850, 0.0099), curled(-0.1025, 0.0090),
            Hand::finger([[0.0010, -0.0560, -0.0880], [-0.0180, -0.0340, -0.0600], [-0.0238, -0.0268, -0.0300], [-0.0226, -0.0226, -0.0070]], [0.0138, 0.0122, 0.0108, 0.0090]),
        ];
        let mut palm: Vec<Bone> = fingers[..4].iter().map(|f| bone(lerp(wrist, f[0].a, 0.18), f[0].a, 0.0130, f[0].ra * 1.04)).collect();
        palm.extend([bone([0.0240, -0.0960, -0.1340], [0.0190, -0.0880, -0.1060], 0.0245, 0.0215), bone([0.0150, -0.0840, -0.1000], [0.0040, -0.0520, -0.0790], 0.0175, 0.0135), bone([0.0150, -0.0900, -0.0960], [0.0120, -0.0960, -0.0800], 0.0165, 0.0130)]);
        Hand { palm, fingers, wrist: ([0.0215, -0.0910, -0.1200], unit([0.0050, 0.0100, 0.0280])), back: [1.0, 0.0, 0.0] }.made()
    })
}

/// The left one under the fore end, about the place where it holds it.
pub fn at_the_fore_end() -> &'static Soft {
    static ONE: OnceLock<Soft> = OnceLock::new();
    ONE.get_or_init(|| {
        let wrist: V = [-0.036, -0.076, -0.088];
        let about = |k: usize, r: f32| {
            let (z, short) = (-0.0330 + 0.0215 * k as f32, [0.008, 0.0, -0.002, 0.0][k]);
            Hand::finger([[0.0060, -0.0505, z], [0.0318, -0.0320, z + 0.0050], [0.0322, -0.0040 - short, z + 0.0075], [0.0258, 0.0165 - short * 1.6, z + 0.0080]], [r * 1.10, r, r * 0.95, r * 0.80])
        };
        let fingers = vec![about(3, 0.0102), about(2, 0.0104), about(1, 0.0101), about(0, 0.0091),
            Hand::finger([[-0.0270, -0.0560, -0.0420], [-0.0335, -0.0330, -0.0160], [-0.0330, -0.0080, 0.0060], [-0.0285, 0.0090, 0.0300]], [0.0138, 0.0124, 0.0108, 0.0088])];
        let mut palm: Vec<Bone> = fingers[..4].iter().map(|f| bone(lerp(wrist, f[0].a, 0.15), f[0].a, 0.0130, f[0].ra * 1.04)).collect();
        palm.extend([bone([-0.0430, -0.0830, -0.0900], [-0.0270, -0.0640, -0.0600], 0.0195, 0.0165), bone([-0.0280, -0.0620, -0.0600], [-0.0060, -0.0500, 0.0100], 0.0155, 0.0150)]);
        Hand { palm, fingers, wrist: ([-0.0400, -0.0785, -0.0840], unit([0.0160, 0.0190, 0.0300])), back: unit([-0.35, -0.94, 0.0]) }.made()
    })
}

/// A hand by itself about its palm: across it to the right, out of its back, ahead. `thumb`: on which side that is.
pub fn free(thumb: f32, shut: bool) -> &'static Soft {
    static ALL: [OnceLock<Soft>; 4] = [const { OnceLock::new() }; 4];
    ALL[usize::from(shut) * 2 + usize::from(thumb > 0.0)].get_or_init(|| {
        let s = thumb.signum();
        let finger = |k: usize| {
            let (x, long, r) = (s * (0.0290 - 0.0195 * k as f32), [0.90, 1.0, 0.95, 0.78][k], [0.0100, 0.0102, 0.0099, 0.0088][k]);
            let z = [0.050, 0.053, 0.049, 0.042][k];
            let j = if shut { [[x, 0.0, z], [x, -0.0120, z + 0.033 * long], [x * 0.95, -0.0390, z + 0.032 * long], [x * 0.9, -0.0530, z + 0.012 * long]] } else { [[x, 0.0, z], [x * 1.05, -0.0070, z + 0.040 * long], [x * 1.07, -0.0170, z + 0.064 * long], [x * 1.05, -0.0300, z + 0.082 * long]] };
            Hand::finger(j, [r * 1.10, r, r * 0.95, r * 0.80])
        };
        let mut fingers: Vec<[Bone; 3]> = (0..4).map(finger).collect();
        fingers.push(Hand::finger(if shut { [[s * 0.0180, -0.0080, -0.0180], [s * 0.0370, -0.0180, 0.0120], [s * 0.0340, -0.0340, 0.0360], [s * 0.0160, -0.0420, 0.0500]] } else { [[s * 0.0180, -0.0060, -0.0180], [s * 0.0400, -0.0140, 0.0120], [s * 0.0470, -0.0220, 0.0380], [s * 0.0480, -0.0280, 0.0600]] }, [0.0138, 0.0122, 0.0106, 0.0088]));
        let mut palm: Vec<Bone> = fingers[..4].iter().map(|f| bone([f[0].a[0] * 0.45, 0.0, -0.0260], f[0].a, 0.0145, f[0].ra * 1.08)).collect();
        palm.extend([bone([0.0, 0.0, -0.0620], [0.0, 0.0, -0.0300], 0.0240, 0.0200), bone([0.0, -0.0080, -0.0160], [0.0, -0.0080, 0.0260], 0.0150, 0.0135)]);
        Hand { palm, fingers, wrist: ([0.0, 0.0, -0.0430], [0.0, 0.0, 1.0]), back: [0.0, 1.0, 0.0] }.made()
    })
}

/// How long the sleeve over an upper arm is as it is made, from the shoulder to the elbow.
pub const UPPER_ARM: f32 = 0.30;

/// That sleeve: pressed together where the elbow bends and under the shoulder, and drawn aslant between. y from the shoulder to the elbow, x to the outer side.
pub fn upper_sleeve() -> &'static Soft {
    static ONE: OnceLock<Soft> = OnceLock::new();
    ONE.get_or_init(|| {
        let ridge = |t: f32| { let v = t.rem_euclid(1.0); 1.0 - (2.0 * v - 1.0).abs().powf(1.6) };
        let cloth = move |p: V| -> f32 {
            let y = p[1].clamp(0.0, UPPER_ARM);
            let off = len([p[0], p[1] - y, p[2]]) - (0.0615 - 0.0070 * y / UPPER_ARM);
            if off.abs() > 0.014 {
                return off;
            }
            let round = p[0].atan2(p[2]);
            let (slow, _) = noise(21, [round.cos() * 1.3 + 3.0, y * 15.0, round.sin() * 1.3 + 3.0]);
            let (quick, _) = noise(23, [round.cos() * 2.6 + 9.0, y * 40.0, round.sin() * 2.6 + 9.0]);
            let elbow = step(UPPER_ARM - 0.12, UPPER_ARM - 0.01, y) * (0.35 + 0.65 * (0.5 - 0.5 * round.sin()));
            let shoulder = step(0.10, 0.02, y) * (0.4 + 0.6 * (0.5 - 0.5 * round.sin()));
            // Folds only take away: what lies over it, a band of its side, stays over it.
            let folds = 0.0052 * elbow * (1.0 - ridge(y * 32.0 + 0.5 * round.cos() + 1.3 * slow)) + 0.0040 * shoulder * (1.0 - ridge(y * 26.0 + 0.4 * round + 1.2 * slow)) + 0.0034 * (1.0 - ridge(y * 8.0 - round * 0.3183 + 1.6 * slow)) * step(0.25, 0.65, slow) + 0.0014 * (1.0 - quick);
            off * 0.94 + folds
        };
        let mut all = Work::default();
        all.grown([-0.075, -0.070, -0.075], [0.075, UPPER_ARM + 0.066, 0.075], 0.0042, &cloth, &|p| step(0.0026, 0.0008, p[2].abs()) * if p[0] < 0.0 { 1.0 } else { 0.0 });
        Soft::of(vec![all.done()])
    })
}

/// How long a forearm is from the elbow to the wrist.
pub const FOREARM: f32 = 0.31;

/// The sleeve over a forearm with the tab at its cuff, the gauntlet of the glove that looks out of it, and the strap about that. y from the elbow to the
/// wrist, x to the outer side.
pub fn sleeve() -> &'static Soft {
    static ONE: OnceLock<Soft> = OnceLock::new();
    ONE.get_or_init(|| {
        const ENDS: f32 = 0.262;
        // A ridge with a round back and a sharp valley, as cloth has it.
        let ridge = |t: f32| { let v = t.rem_euclid(1.0); 1.0 - (2.0 * v - 1.0).abs().powf(1.6) };
        let cloth = move |p: V| -> f32 {
            let y = p[1].clamp(0.0, ENDS + 0.02);
            let d = [p[0], p[1] - y.min(ENDS + 0.01), p[2] * 1.06];
            let wide = 0.0560 - 0.0150 * (y / ENDS) + 0.0030 * (y * 11.0).sin();
            let off = len(d) - wide;
            if off.abs() > 0.014 {
                return off;
            }
            let round = p[0].atan2(p[2]);
            let (slow, _) = noise(11, [round.cos() * 1.3 + 3.0, y * 16.0, round.sin() * 1.3 + 3.0]);
            let (quick, _) = noise(13, [round.cos() * 2.6 + 9.0, y * 42.0, round.sin() * 2.6 + 9.0]);
            // At the elbow it is pressed together on the inner side; from there folds run aslant round the arm; before the cuff it lies in rings.
            let bent = step(0.13, 0.02, y) * (0.35 + 0.65 * (0.5 - 0.5 * round.sin()));
            let gathers = step(0.17, 0.25, y);
            let folds = 0.0052 * bent * ridge(y * 34.0 + 0.55 * round.cos() + 1.3 * slow)
                + 0.0036 * (1.0 - 0.6 * gathers) * ridge(y * 9.0 + round * 0.3183 + 1.7 * slow) * step(0.25, 0.65, slow)
                + 0.0038 * gathers * ridge(y * 50.0 + 0.35 * (round * 2.0).sin() + 1.5 * slow) * step(0.1, 0.5, quick)
                + 0.0014 * (quick - 0.5);
            // The hem is turned over and sewn.
            let hem = 0.0016 * step(ENDS - 0.0150, ENDS - 0.0125, p[1]) - 0.0009 * step(0.0018, 0.0004, (p[1] - ENDS + 0.0155).abs());
            off * 0.94 - folds * step(ENDS + 0.002, ENDS - 0.022, y) - hem
        };
        let open = move |p: V| cloth(p).max(p[1] - ENDS).max(-(len([p[0], 0.0, p[2] * 1.06]) - 0.0362).max(ENDS - 0.034 - p[1]));
        let seam = |p: V| step(0.0022, 0.0006, p[2].abs()) * if p[0] < 0.0 { 1.0 } else { 0.0 };
        let glove = |p: V| -> f32 {
            let y = p[1].clamp(0.225, FOREARM + 0.010);
            let off = len([p[0], p[1] - y, p[2]]) - 0.0325 + 0.0100 * ((y - 0.225) / 0.085);
            off + 0.0016 * (noise(17, mul(p, 75.0)).0 - 0.5) - 0.0010 * ridge(p[1] * 95.0 + noise(18, mul(p, 30.0)).0) * step(0.262, 0.272, p[1]) * step(0.300, 0.288, p[1])
        };
        let (lo, hi) = ([-0.072, -0.066, -0.072], [0.072, 0.276, 0.072]);
        let mut all = [Work::default(), Work::default(), Work::default(), Work::default()];
        all[0].grown(lo, hi, 0.0042, &open, &seam);
        // The tab that draws the cuff together, with its stitched end.
        all[1].grown([-0.056, 0.222, -0.056], [0.056, 0.268, 0.056], 0.0020, &|p| {
            let round = p[0].atan2(p[2]);
            (cloth(p) - 0.0024).max((p[1] - 0.2440).abs() - 0.0090).max((round - 0.9).abs() * 0.045 - 0.052).max(-(cloth(p) + 0.001))
        }, &|p| step(0.0016, 0.0004, ((p[1] - 0.2440).abs() - 0.0070).abs()));
        all[2].grown([-0.045, 0.180, -0.045], [0.045, FOREARM + 0.040, 0.045], 0.0032, &glove, &|p| step(0.0018, 0.0005, p[0].abs()) * if p[2] > 0.0 { 1.0 } else { 0.0 });
        all[3].grown([-0.045, 0.265, -0.045], [0.045, 0.300, 0.045], 0.0020, &|p| (glove(p) - 0.0024).max((p[1] - 0.2840).abs() - 0.0095).max(-(glove(p) + 0.001)), &|_| 0.0);
        Soft::of(all.into_iter().map(Work::done).collect())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_forms_are_shut_look_out_and_are_as_large_as_a_hand() {
        for (name, soft) in [("grip", at_the_grip()), ("fore end", at_the_fore_end()), ("open", free(1.0, false)), ("shut", free(-1.0, true)), ("sleeve", sleeve()), ("upper sleeve", upper_sleeve())] {
            for (k, f) in soft.forms.iter().enumerate() {
                assert!(f.pieces() > 200, "{name} {k}: {}", f.pieces());
                assert!(len(f.leans()) < 2e-3 * f.skin() + 1e-6, "{name} {k}: {:?} of {}", f.leans(), f.skin());
            }
            let f = &soft.forms[0];
            let size = sub(f.hi, f.lo);
            assert!(size.iter().all(|v| (0.05..0.44).contains(v)), "{name}: {size:?}");
        }
    }
}
