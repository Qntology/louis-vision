//! How somebody gets over a thing, as a motion of keys: where his hips, hands and feet are at which part of it. A hand or a foot that carries him keeps its
//! place in the world as long as it does; the joints between are bent to it when he is drawn (figure/people.rs). Everything is said in the frame of
//! the thing: to the right along its near edge, up from the ground he came from, and across it, 0 at its near face.
//! How long it takes is assumed: about as long as a grown man needs who is in a hurry.

use super::moves::soft;

type V = [f32; 3];

/// What there is to get over.
#[derive(Clone, Copy, Debug)]
pub(super) struct Over {
    pub how: How,
    /// How high it is, how deep, and how high the ground behind it lies, over where he stood.
    pub top: f32,
    pub deep: f32,
    pub beyond: f32,
    /// Where he began: to the right and before it. And where he ends behind it.
    pub start: [f32; 2],
    pub end: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum How {
    /// Hands on the sill, one foot on it, the other leg through and down.
    Climbs,
    /// The same until he stands on the sill, and off it into the air.
    Leaps,
    /// At a run, one hand on it, the legs closed beside it.
    Swings,
    /// So low that a high stride does.
    Steps,
}

impl How {
    pub fn steps(self) -> u32 {
        match self { How::Climbs => 36, How::Leaps => 27, How::Swings => 21, How::Steps => 18 }
    }

    /// The part of it at which his hands reach what stands in the opening.
    pub fn breaks_at(self) -> f32 {
        match self { How::Leaps => 0.17, _ => 0.13 }
    }
}

/// Somebody at one moment of it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Body {
    pub hips: V,
    pub neck: V,
    pub head: V,
    pub crown: V,
    pub looks: V,
    /// To his right, at the hips and at the shoulders.
    pub across: [V; 2],
    pub hand: [V; 2],
    pub elbow_to: [V; 2],
    pub foot: [V; 2],
    pub knee_to: [V; 2],
    pub toe: [V; 2],
}

fn unit(v: V) -> V {
    let long = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    v.map(|c| c / long)
}

fn add(a: V, b: V, by: f32) -> V {
    [a[0] + b[0] * by, a[1] + b[1] * by, a[2] + b[2] * by]
}

/// Between keys, smoothly: it goes through every one of them, and rests where two that follow each other are the same.
pub(super) fn along(keys: &[(f32, V)], t: f32) -> V {
    let last = keys.len() - 1;
    if t <= keys[0].0 {
        return keys[0].1;
    }
    if t >= keys[last].0 {
        return keys[last].1;
    }
    let i = keys.windows(2).position(|w| t < w[1].0).unwrap_or(last - 1);
    let speed = |k: usize| -> V {
        if k == 0 || k == last || keys[k].1 == keys[k - 1].1 || keys[k].1 == keys[k + 1].1 {
            return [0.0; 3];
        }
        let (a, b, c) = (keys[k - 1], keys[k], keys[k + 1]);
        std::array::from_fn(|n| {
            let (before, after) = ((b.1[n] - a.1[n]) / (b.0 - a.0), (c.1[n] - b.1[n]) / (c.0 - b.0));
            // At a highest or lowest place it neither rises nor falls, and it never shoots past one.
            if before * after <= 0.0 { 0.0 } else { let mean = (c.1[n] - a.1[n]) / (c.0 - a.0); mean.signum() * mean.abs().min(3.0 * before.abs()).min(3.0 * after.abs()) }
        })
    };
    let (a, b) = (keys[i], keys[i + 1]);
    let long = b.0 - a.0;
    let s = (t - a.0) / long;
    let (va, vb) = (speed(i), speed(i + 1));
    let (s2, s3) = (s * s, s * s * s);
    std::array::from_fn(|n| (2.0 * s3 - 3.0 * s2 + 1.0) * a.1[n] + (s3 - 2.0 * s2 + s) * long * va[n] + (3.0 * s2 - 2.0 * s3) * b.1[n] + (s3 - s2) * long * vb[n])
}

const SPINE: f32 = 0.545;
/// From the ground to an ankle.
const ANKLE: f32 = 0.09;
/// How high over the floor he came from his feet are when he has leapt off a sill.
const OUT: f32 = 0.35;

impl Over {
    /// A trunk that leans forward and to the right by so much, and is turned so far to the right.
    pub(super) fn trunk(hips: V, [lean, side, turned]: V, down: f32) -> ([V; 2], V, V, V, V) {
        let up = unit([side.sin(), lean.cos() * side.cos(), lean.sin() * side.cos()]);
        let neck = add(hips, up, SPINE);
        // The head is held more upright than the back, and bent down where there is little room over it.
        let crown = unit([up[0] * 0.5, up[1] + 0.5, up[2] * (0.75 + down)]);
        let across = |a: f32| { let r = [a.cos(), 0.0, -a.sin()]; let on = r[0] * up[0] + r[1] * up[1] + r[2] * up[2]; unit(add(r, up, -on)) };
        ([across(turned * 0.6), across(turned)], neck, add(neck, crown, 0.165), crown, up)
    }

    /// Where he is when `p` of it, 0 to 1, is done.
    pub fn body(&self, p: f32) -> Body {
        match self.how {
            How::Climbs | How::Leaps => self.climbs(p),
            How::Swings => self.swings(p),
            How::Steps => self.strides(p),
        }
    }

    fn climbs(&self, p: f32) -> Body {
        let leaps = self.how == How::Leaps;
        // The leap is the first part of the climb, up to where he stands on the sill, and then off.
        let t = if leaps { p * 0.78 } else { p };
        // He does not wait with his hands on the sill.
        let t = along(&[(0.0, [0.0; 3]), (0.12, [0.12; 3]), (0.26, [0.3; 3]), (0.68, [0.7; 3]), (1.0, [1.0; 3])], t)[0];
        let (h, g, [sx, sz]) = (self.top, self.beyond, self.start);
        // What is deep is crossed on it: everything behind lies so much farther.
        let more = (self.deep - 0.2).max(0.0);
        let far = |z: f32| z + more;
        // Before a high sill he comes up more by his arms.
        let high = (h - 1.0).max(0.0);
        let mut hips = vec![(0.0, [sx, 0.93, sz]), (0.13, [sx * 0.35, 0.83, -0.45]), (0.2, [0.0, 0.84, -0.4]), (0.29, [0.0, 0.97 + 0.6 * high, -0.37]), (0.42, [0.03, h + 0.24, -0.23]), (0.52, [0.03, h + 0.28, far(-0.07)]), (0.6, [0.02, h + 0.25, far(0.05)])];
        let mut lean = vec![(0.0, [0.05, 0.0, 0.0]), (0.16, [0.62, 0.0, 0.0]), (0.29, [0.6, 0.0, -0.06]), (0.42, [0.92, 0.02, -0.14]), (0.52, [1.08, 0.0, -0.22]), (0.6, [1.08, -0.03, -0.38])];
        // The foot that goes first is the left one.
        let on = [-0.03, h + ANKLE, 0.09];
        let mut left = vec![(0.0, [sx - 0.12, ANKLE, sz + 0.05]), (0.05, [sx * 0.7 - 0.12, ANKLE, (sz + 0.05).min(-0.4)]), (0.2, [-0.12, ANKLE, (-0.5f32).max(sz)]), (0.28, [-0.14, h * 0.35 + 0.1, -0.47]), (0.36, [-0.11, h * 0.85 + 0.12, -0.3]), (0.44, on)];
        left[1].1 = [sx * 0.7 - 0.12, 0.15, (sz * 0.5 - 0.25).min(-0.35)];
        left[2].1 = [-0.12, ANKLE, -0.5];
        left.insert(2, (0.12, left[2].1));
        // The other pushes off last and is drawn through after him.
        let mut right = vec![(0.0, [sx + 0.13, ANKLE, sz - 0.07]), (0.05, [sx * 0.6 + 0.13, ANKLE, sz - 0.07]), (0.14, [0.14, ANKLE, -0.38]), (0.23, [0.14, ANKLE, -0.38]), (0.31, [0.14, 0.18 + 0.6 * high, -0.38]), (0.38, [0.15, 0.4 + 0.5 * high, -0.44]), (0.46, [0.19, h * 0.5 + 0.38, -0.42]), (0.53, [0.24, h + 0.2, -0.28]), (0.6, [0.2, h + 0.26, 0.04])];
        let grips = [[-0.27, h + 0.03, 0.12], [0.25, h + 0.03, 0.12]];
        let mut hands = [vec![(0.0, [sx - 0.27, 0.95, sz + 0.05]), (0.085, [sx * 0.5 - 0.27, h * 0.7 + 0.4, sz * 0.45 - 0.05]), (0.18, grips[0])], vec![(0.0, [sx + 0.27, 0.95, sz + 0.05]), (0.085, [sx * 0.5 + 0.26, h * 0.7 + 0.4, sz * 0.45 - 0.05]), (0.18, grips[1]), (0.45, grips[1]), (0.53, [0.3, h + 0.2, far(0.42)]), (0.6, [0.34, h + 0.12, far(0.62)])]];
        if leaps {
            // Off the sill: the foot on it stretches, and he is out in the air.
            hips.extend([(0.68, [0.0, h + 0.38, far(0.34)]), (0.78, [0.0, 0.92 + OUT, self.end - 0.08])]);
            lean.extend([(0.68, [0.62, 0.0, 0.0]), (0.78, [0.23, 0.0, 0.0])]);
            left.extend([(0.68, on), (0.715, [-0.1, h + 0.17, 0.24]), (0.78, [-0.21, 0.34 + OUT, self.end - 0.3])]);
            right.extend([(0.68, [0.18, h - 0.05, far(0.5)]), (0.78, [0.22, 0.24 + OUT, self.end + 0.16])]);
            hands[0].extend([(0.56, grips[0]), (0.66, [-0.42, h + 0.5, far(0.42)]), (0.78, [-0.66, 1.46 + OUT, self.end + 0.14])]);
            hands[1].extend([(0.68, [0.44, h + 0.5, far(0.7)]), (0.78, [0.64, 1.52 + OUT, self.end + 0.02])]);
        } else {
            hips.extend([(0.68, [0.03, h + 0.14, far(0.25)]), (0.76, [0.05, (h - 0.03).max(0.78 + g), far(0.39)]), (0.87, [0.03, 0.79 + g, far(0.47)]), (0.94, [0.0, 0.83 + g, self.end - 0.06]), (1.0, [0.0, 0.92 + g, self.end])]);
            lean.extend([(0.68, [0.92, -0.05, -0.5]), (0.76, [0.6, -0.08, -0.3]), (0.87, [0.42, -0.02, 0.06]), (1.0, [0.08, 0.0, 0.0])]);
            left.extend([(0.74, on), (0.8, [-0.14, h + 0.17, far(0.26)]), (0.88, [-0.17, (h * 0.62 + g * 0.38).max(g + 0.3), far(0.45)]), (1.0, [-0.13, ANKLE + g, self.end + 0.14])]);
            let lands = [0.15, ANKLE + g, far(0.5)];
            right.extend([(0.67, [0.2, h + 0.17, far(0.36)]), (0.75, [0.18, h * 0.5 + 0.12 + g * 0.5, far(0.5)]), (0.85, lands), (1.0, lands)]);
            hands[0].extend([(0.62, if more > 0.0 { add(grips[0], [0.0, 0.0, 1.0], more) } else { grips[0] }), (0.84, [-0.34, h + 0.12, far(0.44)]), (1.0, [-0.27, 0.95 + g, self.end + 0.05])]);
            hands[1].extend([(0.72, [0.36, 1.15 + 0.5 * g, far(0.72)]), (0.87, [0.32, 1.02 + g, far(0.74)]), (1.0, [0.27, 0.95 + g, self.end + 0.05])]);
        }
        if more > 0.0 {
            // On something deep he goes on over it: the foot that carries him goes with the middle of him. Of a wall no foot slides.
            let at = left.iter().position(|k| k.1 == on).expect("he sets it down");
            for k in left[at + 1..].iter_mut().filter(|k| k.1 == on) {
                k.1[2] += more;
            }
        }
        let (hips, lean) = (along(&hips, t), along(&lean, t));
        let under = soft(0.3, 0.5, t) * (1.0 - soft(0.62, 0.78, t));
        let (across, neck, head, crown, up) = Self::trunk(hips, lean, 0.35 * under);
        // One leg is drawn up before his chest, the other comes after it from the side.
        let (up_left, up_right) = (soft(0.18, 0.3, t) * (1.0 - soft(0.8, 0.95, t)), soft(0.34, 0.5, t) * (1.0 - soft(0.62, 0.76, t)));
        let knee = |a: V, b: V, by: f32| unit(add(a.map(|v| v * (1.0 - by)), b, by));
        let toe = |a: V, b: V, by: f32| unit(add(a.map(|v| v * (1.0 - by)), b, by));
        let pushes = soft(0.2, 0.3, t) * (1.0 - soft(0.4, 0.42, t));
        Body {
            hips, neck, head, crown, across,
            looks: unit(add([0.0, -0.45 + 0.35 * soft(0.4, 0.7, t), 1.0], up, -0.1)),
            hand: [along(&hands[0], t), along(&hands[1], t)],
            elbow_to: [-1.0f32, 1.0].map(|side| unit([side * (0.9 - 0.65 * soft(0.62, 0.8, t)), -0.5 + 0.4 * under - 0.4 * soft(0.62, 0.8, t), -0.5])),
            foot: [along(&left, t), along(&right, t)],
            knee_to: [knee([-0.2, 0.0, 1.0], [-0.75, 0.8, 0.5], up_left), knee([0.2, 0.0, 1.0], [0.95, 0.65, 0.5], up_right)],
            toe: [toe([-0.1, 0.0, 1.0], [-0.1, -0.9, 0.6], pushes), toe([0.12, 0.0, 1.0], [0.35, -0.8, 0.5], soft(0.27, 0.36, t) * (1.0 - soft(0.72, 0.84, t)))],
        }
    }

    fn swings(&self, p: f32) -> Body {
        let (h, g, [sx, sz]) = (self.top, self.beyond, self.start);
        let (w, e) = (self.deep, self.end);
        let mid = w / 2.0;
        let grip = [-0.3, h + 0.03, (0.4 * w).clamp(0.08, 0.25)];
        let hips = along(&[(0.0, [sx, 0.9, sz]), (0.18, [0.02, 0.82, -0.42]), (0.3, [0.1, 0.92f32.max(h + 0.2), -0.22]), (0.46, [0.2, h + 0.33, mid + 0.04]), (0.6, [0.16, h + 0.28, w + 0.2]), (0.74, [0.06, 0.8 + g, w + 0.44]), (0.86, [0.02, 0.82 + g, w + 0.62]), (1.0, [0.0, 0.9 + g, e])], p);
        let lean = along(&[(0.0, [0.16, 0.0, 0.0]), (0.18, [0.5, -0.1, -0.1]), (0.3, [0.52, -0.42, -0.2]), (0.46, [0.42, -0.72, -0.15]), (0.6, [0.3, -0.45, 0.1]), (0.76, [0.38, -0.05, 0.1]), (1.0, [0.16, 0.0, 0.0])], p);
        let (across, neck, head, crown, _) = Self::trunk(hips, lean, 0.0);
        // He leaves the ground with the left foot; both legs go over closed, and the right one comes down first.
        let left = along(&[(0.0, [sx - 0.1, ANKLE, sz - 0.2]), (0.1, [sx * 0.5 - 0.1, 0.2, sz * 0.5 - 0.35]), (0.15, [-0.06, ANKLE, -0.5]), (0.24, [-0.06, ANKLE, -0.5]), (0.36, [0.3, h * 0.6 + 0.4, -0.38]), (0.5, [0.62, h + 0.24, mid - 0.02]), (0.62, [0.48, h + 0.16, w + 0.24]), (0.76, [0.1, 0.3 + g, w + 0.44]), (0.92, [-0.1, ANKLE + g, w + 0.98]), (1.0, [-0.1, ANKLE + g, w + 0.98])], p);
        let lands = [0.1, ANKLE + g, w + 0.56];
        let right = along(&[(0.0, [sx + 0.1, ANKLE, sz + 0.15]), (0.08, [sx * 0.4 + 0.1, ANKLE, sz + 0.15]), (0.22, [0.28, 0.44, -0.46]), (0.35, [0.52, h + 0.18, -0.2]), (0.48, [0.7, h + 0.28, mid + 0.12]), (0.6, [0.5, h * 0.8 + 0.15 + 0.2 * g, w + 0.42]), (0.73, lands), (0.92, lands), (1.0, [0.12, 0.16 + g, e - 0.3])], p);
        let hand = [
            along(&[(0.0, [sx - 0.27, 1.05, sz + 0.2]), (0.14, [-0.3, h + 0.3, -0.2]), (0.24, grip), (0.49, grip), (0.63, [-0.4, h + 0.35, w + 0.35]), (1.0, [-0.27, 1.12 + g, e + 0.12])], p),
            along(&[(0.0, [sx + 0.27, 1.05, sz]), (0.3, [0.5, 1.25, -0.05]), (0.5, [0.55, h + 0.95, mid + 0.35]), (0.72, [0.42, 1.2 + g, w + 0.6]), (1.0, [0.27, 1.12 + g, e])], p),
        ];
        let air = soft(0.24, 0.4, p) * (1.0 - soft(0.56, 0.7, p));
        let knee = |side: f32| unit([side * 0.15 * (1.0 - air) + 0.35 * air, 0.55 * air, 1.0]);
        let toe = |side: f32| unit([side * 0.1 * (1.0 - air) + 0.75 * air, -0.35 * air, 1.0 - 0.5 * air]);
        Body { hips, neck, head, crown, looks: unit([0.0, -0.25, 1.0]), across, hand, elbow_to: [[-0.8, 0.0, -0.7], [0.8, -0.6, -0.4]], foot: [left, right], knee_to: [knee(-1.0), knee(1.0)], toe: [toe(-1.0), toe(1.0)] }
    }

    fn strides(&self, p: f32) -> Body {
        let (h, g, [sx, sz]) = (self.top, self.beyond, self.start);
        let (w, e) = (self.deep, self.end);
        let hips = along(&[(0.0, [sx, 0.88, sz]), (0.2, [0.0, 0.86, -0.42]), (0.36, [0.0, 0.94, -0.12]), (0.5, [0.0, 0.9f32.max(h + 0.5), w / 2.0 + 0.08]), (0.66, [0.0, 0.86 + g, w + 0.34]), (0.82, [0.0, 0.87 + g, w + 0.58]), (1.0, [0.0, 0.9 + g, e])], p);
        let lean = along(&[(0.0, [0.15, 0.0, 0.0]), (0.36, [0.28, 0.0, 0.12]), (0.6, [0.32, 0.0, -0.08]), (1.0, [0.15, 0.0, 0.0])], p);
        let (across, neck, head, crown, _) = Self::trunk(hips, lean, 0.0);
        let (from, lands) = ([-0.08, ANKLE, -0.38], [0.09, ANKLE + g, w + 0.36]);
        let left = along(&[(0.0, [sx - 0.1, ANKLE, sz - 0.2]), (0.08, [sx * 0.5 - 0.1, 0.18, sz * 0.5 - 0.3]), (0.16, from), (0.33, from), (0.48, [-0.11, h * 0.6 + 0.3, -0.34]), (0.62, [-0.14, h + 0.25, w * 0.5]), (0.76, [-0.12, h * 0.5 + 0.2 + g * 0.5, w + 0.46]), (0.96, [-0.09, ANKLE + g, e + 0.2]), (1.0, [-0.09, ANKLE + g, e + 0.2])], p);
        let right = along(&[(0.0, [sx + 0.1, ANKLE, sz + 0.1]), (0.1, [sx * 0.4 + 0.1, ANKLE, sz + 0.1]), (0.24, [0.1, h * 0.7 + 0.25, -0.38]), (0.38, [0.11, h + 0.26, 0.02]), (0.5, [0.1, h * 0.6 + 0.2, w + 0.26]), (0.6, lands), (0.78, lands), (1.0, [0.1, 0.24 + g, w + 0.55])], p);
        let swing = along(&[(0.0, [0.0; 3]), (0.38, [0.0, 0.0, 0.3]), (0.72, [0.0, 0.0, -0.28]), (1.0, [0.0; 3])], p)[2];
        let hand = |side: f32| [side * 0.3, neck[1] - 0.42, neck[2] + 0.12 - side * swing];
        Body { hips, neck, head, crown, looks: unit([0.0, -0.3, 1.0]), across, hand: [hand(-1.0), hand(1.0)], elbow_to: [[-0.3, -0.2, -1.0], [0.3, -0.2, -1.0]], foot: [left, right], knee_to: [[-0.15, 0.2, 1.0], [0.15, 0.2, 1.0]], toe: [unit([-0.1, -0.1, 1.0]), unit([0.1, -0.1, 1.0])] }
    }

    /// When he is himself again at both ends of it: 0 there, 1 where the keys say all.
    pub fn takes_over(&self, p: f32) -> f32 {
        soft(0.0, 0.12, p) * if self.how == How::Leaps { 1.0 } else { 1.0 - soft(0.93, 1.0, p) }
    }

    /// Where a round meets him: under his head, and his lowest foot. To the right, up, across; and how much lower his head is than of one who stands.
    pub fn stands_at(&self, p: f32) -> (V, f32) {
        let b = self.body(p);
        // In the air his feet hang free, as they do in the fall that follows.
        let out = if self.how == How::Leaps { soft(0.84, 1.0, p) } else { 0.0 };
        let low = (b.foot[0][1].min(b.foot[1][1]) - ANKLE - (0.24 - ANKLE) * out).max(self.beyond.min(0.0));
        let dips = low + 1.78 - (b.head[1] + 0.145);
        let part = self.takes_over(p);
        let from = if p < 0.5 { [self.start[0], 0.0, self.start[1]] } else { [0.0, if self.how == How::Leaps { low } else { self.beyond }, self.end] };
        let to = [b.head[0], low, b.head[2] - 0.05 - 0.03 * out];
        (std::array::from_fn(|k| from[k] + (to[k] - from[k]) * part), dips * part)
    }
}
