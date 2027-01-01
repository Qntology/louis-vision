//! Forms that are made as a workshop makes them: cut from the outline of a side with holes and pockets in it and its edges taken off, turned on a lathe,
//! or drawn along a bow. A form is a shut skin of small flat pieces with the way each corner of them looks, kept in boxes within boxes, so that a line of
//! sight finds where it meets it after a few questions. What is made once serves every gun of its kind.
//!
//! The side of a gun is said by pairs: how far along (z), how far up (y). x is across, to its right.

use super::solid::{add, cross, dot, len, lerp, mul, sub, unit, V};

/// One long, however small it was.
fn way_of(v: V) -> V {
    let l = len(v);
    if l > 1e-18 { mul(v, 1.0 / l) } else { [0.0; 3] }
}

/// A place on a side: along and up.
pub type P = (f32, f32);

/// Edges that turn less than this (by its cosine) are one bow to the eye.
const SMOOTH: f32 = 0.80;

#[derive(Clone, Copy)]
struct Tri {
    v: [V; 3],
    n: [V; 3],
    /// 1 on an edge that was taken off, where hands rub, and on a seam of cloth or leather.
    worn: [f32; 3],
}

/// What is asked first of every piece: a corner, two sides.
#[derive(Clone, Copy)]
struct Flat {
    a: V,
    u: V,
    v: V,
}

#[derive(Clone, Copy)]
struct Node {
    lo: V,
    /// The first of its pieces, or its first child: the second follows that one.
    first: u32,
    hi: V,
    /// How many pieces; 0: it has children.
    many: u32,
}

/// A form that is ready to be looked at.
pub struct Form {
    flats: Vec<Flat>,
    /// How each piece looks at its corners, and how worn it is.
    looks: Vec<([V; 3], V)>,
    nodes: Vec<Node>,
    /// The places of it that stand out farthest, some hundred ways round.
    pub tips: Vec<V>,
    pub lo: V,
    pub hi: V,
}

impl std::fmt::Debug for Form {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Form of {} pieces from {:?} to {:?}", self.flats.len(), self.lo, self.hi)
    }
}

const LEAF: usize = 4;

impl Form {
    fn new(mut all: Vec<Tri>) -> Self {
        let mut nodes = vec![Node { lo: [0.0; 3], hi: [0.0; 3], first: 0, many: 0 }];
        let n = all.len();
        split(&mut all, 0, n, 0, &mut nodes);
        let (lo, hi) = (nodes[0].lo, nodes[0].hi);
        let mut tips: Vec<V> = (0..160).filter_map(|k| {
            // Evenly over a ball, and straight down, up and to the sides, where most things have a flat side.
            let d = if k < 6 { let mut d = [0.0; 3]; d[k / 2] = if k % 2 == 0 { 1.0 } else { -1.0 }; d } else { let (y, a) = (1.0 - 2.0 * (k as f32 - 5.5) / 154.0, k as f32 * 2.399_963); let r = (1.0 - y * y).max(0.0).sqrt(); [r * a.cos(), y, r * a.sin()] };
            all.iter().flat_map(|t| t.v).max_by(|a, b| dot(*a, d).total_cmp(&dot(*b, d)))
        }).collect();
        tips.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).then(a[2].total_cmp(&b[2])));
        tips.dedup();
        Form {
            tips,
            flats: all.iter().map(|t| Flat { a: t.v[0], u: sub(t.v[1], t.v[0]), v: sub(t.v[2], t.v[0]) }).collect(),
            looks: all.iter().map(|t| (t.n, t.worn)).collect(),
            nodes,
            lo,
            hi,
        }
    }

    pub fn pieces(&self) -> usize {
        self.flats.len()
    }

    /// The middle of one of its pieces, for tests.
    pub fn some(&self, k: usize) -> (V, V) {
        let f = &self.flats[k % self.flats.len()];
        (add(f.a, mul(add(f.u, f.v), 1.0 / 3.0)), way_of(cross(f.u, f.v)))
    }

    /// Every piece as a way out as long as it is large, all together: nothing where a skin is shut. And how large all of it is.
    pub fn leans(&self) -> V {
        self.flats.iter().fold([0.0; 3], |s, f| add(s, mul(cross(f.u, f.v), 0.5)))
    }

    pub fn skin(&self) -> f32 {
        self.flats.iter().map(|f| len(cross(f.u, f.v)) * 0.5).sum()
    }

    /// How far along `d` a line comes into the box about it; nothing where it goes by.
    pub fn begins(&self, o: V, d: V) -> Option<f32> {
        let (mut near, mut far) = (0.0f32, f32::INFINITY);
        for k in 0..3 {
            let by = 1.0 / if d[k].abs() < 1e-9 { 1e-9f32.copysign(d[k]) } else { d[k] };
            let (a, b) = ((self.lo[k] - o[k]) * by, (self.hi[k] - o[k]) * by);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        (near <= far).then_some(near)
    }

    /// Whether something of it may be met by lines that go apart from `d`, which is one long, by no more than `wide` a metre.
    pub fn is_near(&self, o: V, d: V, wide: f32) -> bool {
        let mut waits = [0u32; 40];
        let mut n = 1;
        while n > 0 {
            n -= 1;
            let node = &self.nodes[waits[n] as usize];
            let (to, half) = (sub(mul(add(node.lo, node.hi), 0.5), o), mul(sub(node.hi, node.lo), 0.5));
            let r = len(half);
            let on = dot(to, d);
            if on < -r {
                continue;
            }
            let off = sub(to, mul(d, on));
            let least = r + (on + r).max(0.0) * wide;
            if dot(off, off) > least * least {
                continue;
            }
            if node.many > 0 {
                return true;
            }
            (waits[n], waits[n + 1]) = (node.first, node.first + 1);
            n += 2;
        }
        false
    }

    /// Where a line first comes into it, if that is before `least`: how far along `d`, the way its skin looks there, and how worn it is.
    pub fn meets(&self, o: V, d: V, least: f32) -> Option<(f32, V, f32)> {
        let by = d.map(|v| 1.0 / if v.abs() < 1e-9 { 1e-9f32.copysign(v) } else { v });
        let enters = |n: &Node, best: f32| -> f32 {
            let (mut near, mut far) = (0.0f32, best);
            for k in 0..3 {
                let (a, b) = ((n.lo[k] - o[k]) * by[k], (n.hi[k] - o[k]) * by[k]);
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
            if near <= far { near } else { f32::INFINITY }
        };
        let mut best = (least, 0usize, 0.0f32, 0.0f32);
        if enters(&self.nodes[0], best.0) == f32::INFINITY {
            return None;
        }
        let mut waits = [(0u32, 0.0f32); 40];
        let mut n = 1;
        while n > 0 {
            n -= 1;
            let (at, from) = waits[n];
            if from >= best.0 {
                continue;
            }
            let node = &self.nodes[at as usize];
            if node.many > 0 {
                let from = node.first as usize;
                for (k, f) in self.flats[from..from + node.many as usize].iter().enumerate() {
                    let p = cross(d, f.v);
                    let det = dot(f.u, p);
                    // Only from outside: what shows its back lies behind something else of it.
                    if det <= 1e-14 {
                        continue;
                    }
                    let t = sub(o, f.a);
                    let u = dot(t, p);
                    if u < -1e-6 * det || u > det * 1.000_001 {
                        continue;
                    }
                    let q = cross(t, f.u);
                    let v = dot(d, q);
                    if v < -1e-6 * det || u + v > det * 1.000_001 {
                        continue;
                    }
                    let far = dot(f.v, q) / det;
                    if far > 0.0 && far < best.0 {
                        best = (far, from + k, u / det, v / det);
                    }
                }
                continue;
            }
            let (a, b) = (node.first, node.first + 1);
            let (x, y) = (enters(&self.nodes[a as usize], best.0), enters(&self.nodes[b as usize], best.0));
            for next in if x < y { [(b, y), (a, x)] } else { [(a, x), (b, y)] } {
                if next.1 < f32::INFINITY {
                    waits[n] = next;
                    n += 1;
                }
            }
        }
        (best.0 < least).then(|| {
            let (looks, worn) = &self.looks[best.1];
            let (u, v) = (best.2, best.3);
            (best.0, add(add(mul(looks[0], 1.0 - u - v), mul(looks[1], u)), mul(looks[2], v)), worn[0] * (1.0 - u - v) + worn[1] * u + worn[2] * v)
        })
    }
}

/// Parts the pieces from `a` to `b` into two heaps that lie apart, until few are left.
fn split(all: &mut [Tri], a: usize, b: usize, at: usize, nodes: &mut Vec<Node>) {
    let (mut lo, mut hi, mut mlo, mut mhi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3], [f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let mid = |t: &Tri, k: usize| (t.v[0][k] + t.v[1][k] + t.v[2][k]) / 3.0;
    for t in &all[a..b] {
        for k in 0..3 {
            for v in &t.v {
                (lo[k], hi[k]) = (lo[k].min(v[k]), hi[k].max(v[k]));
            }
            (mlo[k], mhi[k]) = (mlo[k].min(mid(t, k)), mhi[k].max(mid(t, k)));
        }
    }
    let slack = 1e-6;
    (nodes[at].lo, nodes[at].hi) = (lo.map(|v| v - slack), hi.map(|v| v + slack));
    let k = (0..3).max_by(|i, j| (mhi[*i] - mlo[*i]).total_cmp(&(mhi[*j] - mlo[*j]))).unwrap_or(0);
    if b - a <= LEAF || mhi[k] - mlo[k] < 1e-7 {
        (nodes[at].first, nodes[at].many) = (a as u32, (b - a) as u32);
        return;
    }
    // Where the two boxes have the least skin for what is in them, tried at some places on the longest way.
    const TRIES: usize = 12;
    let place = |t: &Tri| (((mid(t, k) - mlo[k]) / (mhi[k] - mlo[k]) * TRIES as f32) as usize).min(TRIES - 1);
    let mut bins = [([f32::INFINITY; 3], [f32::NEG_INFINITY; 3], 0usize); TRIES];
    for t in &all[a..b] {
        let bin = &mut bins[place(t)];
        bin.2 += 1;
        for v in &t.v {
            for i in 0..3 {
                (bin.0[i], bin.1[i]) = (bin.0[i].min(v[i]), bin.1[i].max(v[i]));
            }
        }
    }
    let skin = |some: &[([f32; 3], [f32; 3], usize)]| {
        let (mut lo, mut hi, mut n) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3], 0);
        for s in some {
            n += s.2;
            for i in 0..3 {
                (lo[i], hi[i]) = (lo[i].min(s.0[i]), hi[i].max(s.1[i]));
            }
        }
        let e = sub(hi, lo);
        if n == 0 { 0.0 } else { (e[0] * e[1] + e[1] * e[2] + e[2] * e[0]) * n as f32 }
    };
    let cut = (1..TRIES).min_by(|i, j| (skin(&bins[..*i]) + skin(&bins[*i..])).total_cmp(&(skin(&bins[..*j]) + skin(&bins[*j..])))).unwrap_or(1);
    let mut m = a;
    for i in a..b {
        if place(&all[i]) < cut {
            all.swap(i, m);
            m += 1;
        }
    }
    if m == a || m == b {
        m = (a + b) / 2;
        all[a..b].sort_by(|s, t| mid(s, k).total_cmp(&mid(t, k)));
    }
    let first = nodes.len();
    nodes.extend([Node { lo: [0.0; 3], hi: [0.0; 3], first: 0, many: 0 }; 2]);
    (nodes[at].first, nodes[at].many) = (first as u32, 0);
    split(all, a, m, first, nodes);
    split(all, m, b, first + 1, nodes);
}

/// An outline by its corners, each with the radius it is rounded by.
pub fn bowed(corners: &[(f32, f32, f32)]) -> Vec<P> {
    let n = corners.len();
    let mut out = Vec::with_capacity(n * 3);
    for k in 0..n {
        let (a, p, b) = (corners[(k + n - 1) % n], corners[k], corners[(k + 1) % n]);
        let (u, v) = ((p.0 - a.0, p.1 - a.1), (b.0 - p.0, b.1 - p.1));
        let (lu, lv) = (u.0.hypot(u.1).max(1e-9), v.0.hypot(v.1).max(1e-9));
        let (u, v) = ((u.0 / lu, u.1 / lu), (v.0 / lv, v.1 / lv));
        let turn = (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1);
        let reach = (p.2 * (turn.abs() / 2.0).tan()).min(lu * 0.49).min(lv * 0.49);
        if p.2 <= 0.0 || turn.abs() < 0.05 || reach < 1e-5 {
            out.push((p.0, p.1));
            continue;
        }
        let r = reach / (turn.abs() / 2.0).tan();
        let s = turn.signum();
        let from = (p.0 - u.0 * reach, p.1 - u.1 * reach);
        let mid = (from.0 - u.1 * r * s, from.1 + u.0 * r * s);
        let steps = (turn.abs() / 0.33).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let (sin, cos) = (turn * i as f32 / steps as f32).sin_cos();
            let d = (from.0 - mid.0, from.1 - mid.1);
            out.push((mid.0 + d.0 * cos - d.1 * sin, mid.1 + d.0 * sin + d.1 * cos));
        }
    }
    out
}

/// A rounded box as an outline: its middle, half its size, and the radius of its corners.
pub fn oblong(mid: P, half: P, r: f32) -> Vec<P> {
    bowed(&[(mid.0 - half.0, mid.1 - half.1, r), (mid.0 + half.0, mid.1 - half.1, r), (mid.0 + half.0, mid.1 + half.1, r), (mid.0 - half.0, mid.1 + half.1, r)])
}

pub fn circle(mid: P, r: f32, n: usize) -> Vec<P> {
    (0..n).map(|k| { let (s, c) = (k as f32 * std::f32::consts::TAU / n as f32).sin_cos(); (mid.0 + r * c, mid.1 + r * s) }).collect()
}

fn area(line: &[P]) -> f32 {
    (0..line.len()).map(|i| { let (a, b) = (line[i], line[(i + 1) % line.len()]); a.0 * b.1 - b.0 * a.1 }).sum::<f32>() * 0.5
}

fn turned_left(mut line: Vec<P>) -> Vec<P> {
    line.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < 1e-6);
    if area(&line) < 0.0 {
        line.reverse();
    }
    line
}

/// The way out of each side of an outline that is turned to the left.
fn outs(line: &[P]) -> Vec<P> {
    (0..line.len()).map(|i| { let (a, b) = (line[i], line[(i + 1) % line.len()]); let l = (b.0 - a.0).hypot(b.1 - a.1).max(1e-9); ((b.1 - a.1) / l, -(b.0 - a.0) / l) }).collect()
}

/// The same outline so much smaller all round.
fn inset(line: &[P], by: f32) -> Vec<P> {
    let out = outs(line);
    let n = line.len();
    let mut all: Vec<P> = (0..n).map(|i| {
        let (a, b) = (out[(i + n - 1) % n], out[i]);
        let k = by / (1.0 + a.0 * b.0 + a.1 * b.1).max(0.35);
        (line[i].0 - (a.0 + b.0) * k, line[i].1 - (a.1 + b.1) * k)
    }).collect();
    // A corner that was rounded by less than is taken off is a sharp one now: sides that would run backwards shrink to the place where their neighbours meet.
    let back = |all: &[P], i: usize| { let (a, b) = (all[i], all[(i + 1) % n]); -(b.1 - a.1) * out[i].0 + (b.0 - a.0) * out[i].1 > -1e-7 };
    for _ in 0..4 {
        let Some(from) = (0..n).find(|i| !back(&all, *i)) else { break };
        let (mut k, mut any) = (0, false);
        while k < n {
            let i = (from + k) % n;
            if !back(&all, i) {
                k += 1;
                continue;
            }
            let many = (0..n).take_while(|j| back(&all, (i + j) % n)).count();
            let (p, q) = ((i + n - 1) % n, (i + many) % n);
            let high = |e: usize| out[e].0 * line[e].0 + out[e].1 * line[e].1 - by;
            let det = out[p].0 * out[q].1 - out[p].1 * out[q].0;
            let at = if det.abs() > 0.05 { ((high(p) * out[q].1 - high(q) * out[p].1) / det, (high(q) * out[p].0 - high(p) * out[q].0) / det) } else { let (a, b) = (all[i], all[(i + many) % n]); ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0) };
            (0..=many).for_each(|j| all[(i + j) % n] = at);
            (k, any) = (k + many.max(1), true);
        }
        if !any {
            break;
        }
    }
    all
}

/// A hole in a side.
pub struct Cut {
    line: Vec<P>,
    /// From its right side (1), its left (-1) or through all of it (0), and how deep.
    side: i8,
    deep: f32,
    /// How far its edge is broken.
    edge: f32,
}

pub fn through(line: Vec<P>, edge: f32) -> Cut {
    Cut { line, side: 0, deep: 0.0, edge }
}

/// A pocket in the right side (1) or the left one (-1).
pub fn pocket(side: i8, line: Vec<P>, deep: f32, edge: f32) -> Cut {
    Cut { line, side, deep, edge }
}

/// Pieces while a form grows.
#[derive(Default)]
pub struct Work {
    all: Vec<Tri>,
}

impl Work {
    pub fn done(self) -> Form {
        Form::new(self.all)
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    fn tri(&mut self, v: [V; 3], n: [V; 3], worn: f32) {
        self.tri_of(v, n, [worn; 3]);
    }

    fn tri_of(&mut self, v: [V; 3], n: [V; 3], worn: V) {
        let out = cross(sub(v[1], v[0]), sub(v[2], v[0]));
        if dot(out, out) < 1e-18 {
            return;
        }
        let mean = add(add(n[0], n[1]), n[2]);
        self.all.push(if dot(out, mean) >= 0.0 { Tri { v, n, worn } } else { Tri { v: [v[0], v[2], v[1]], n: [n[0], n[2], n[1]], worn: [worn[0], worn[2], worn[1]] } });
    }

    fn quad(&mut self, v: [V; 4], n: [V; 4], worn: f32) {
        self.tri([v[0], v[1], v[2]], [n[0], n[1], n[2]], worn);
        self.tri([v[0], v[2], v[3]], [n[0], n[2], n[3]], worn);
    }

    /// What is made in `make`, set down elsewhere: `axes` are its right, up and fore there, one long each.
    pub fn set(&mut self, o: V, axes: [V; 3], make: impl FnOnce(&mut Work)) {
        let mut own = Work::default();
        make(&mut own);
        let way = |v: V| add(add(mul(axes[0], v[0]), mul(axes[1], v[1])), mul(axes[2], v[2]));
        for t in own.all {
            self.tri_of(t.v.map(|v| add(o, way(v))), t.n.map(way), t.worn);
        }
    }

    /// The same on both sides.
    pub fn twice(&mut self, make: impl Fn(&mut Work, f32)) {
        make(self, -1.0);
        make(self, 1.0);
    }

    /// The walls about an outline through rows of (how far in, where across, how far the skin has turned from the side to the face: -1 to 1).
    fn walls(&mut self, line: &[P], hole: bool, rows: &[(f32, f32, f32)], rounded: bool) {
        let out = outs(line);
        let n = line.len();
        let s = if hole { -1.0 } else { 1.0 };
        let at: Vec<Vec<P>> = rows.iter().map(|r| if r.0 == 0.0 { line.to_vec() } else { inset(line, r.0 * s) }).collect();
        let bow = |i: usize| { let (a, b) = (out[(i + n - 1) % n], out[i]); if a.0 * b.0 + a.1 * b.1 > SMOOTH { let m = (a.0 + b.0, a.1 + b.1); let l = m.0.hypot(m.1); Some((m.0 / l, m.1 / l)) } else { None } };
        for i in 0..n {
            let j = (i + 1) % n;
            let (ni, nj) = (bow(i).unwrap_or(out[i]), bow(j).unwrap_or(out[i]));
            for k in 0..rows.len() - 1 {
                let (p, q) = (rows[k], rows[k + 1]);
                let broken = p.0 != q.0;
                let turns = if rounded { [p.2, q.2] } else { [(p.2 + q.2) / 2.0; 2] };
                let way = |n: P, turn: f32| { let (sin, cos) = (turn * std::f32::consts::FRAC_PI_2).sin_cos(); [sin, s * n.1 * cos, s * n.0 * cos] };
                let v = |row: usize, i: usize| [rows[row].1, at[row][i].1, at[row][i].0];
                self.quad([v(k, i), v(k, j), v(k + 1, j), v(k + 1, i)], [way(ni, turns[0]), way(nj, turns[0]), way(nj, turns[1]), way(ni, turns[1])], if broken { 1.0 } else { 0.0 });
            }
        }
    }

    fn face(&mut self, line: &[P], holes: &[Vec<P>], x: f32, looks: f32) {
        for t in parted(line, holes) {
            self.tri(t.map(|p| [x, p.1, p.0]), [[looks, 0.0, 0.0]; 3], 0.0);
        }
    }

    /// A plate of this outline from one x to the other. `edge`: how much is taken off its edges, in so many `steps`: 1 is a cut, more make them round.
    pub fn slab(&mut self, line: &[P], x: [f32; 2], edge: f32, steps: usize, cuts: &[Cut]) {
        let line = turned_left(line.to_vec());
        let wide = |of: &dyn Fn(&P) -> f32| line.iter().map(of).fold(f32::NEG_INFINITY, f32::max) + line.iter().map(|p| -of(p)).fold(f32::NEG_INFINITY, f32::max);
        let e = edge.min((x[1] - x[0]) * 0.49).min(wide(&|p| p.0).min(wide(&|p| p.1)) * 0.42);
        let bow = |k: usize| { let t = k as f32 / steps.max(1) as f32; if steps <= 1 { (e * (1.0 - t), e * t, 1.0 - t) } else { let (s, c) = (t * std::f32::consts::FRAC_PI_2).sin_cos(); (e * (1.0 - s), e * (1.0 - c), 1.0 - t) } };
        let mut rows: Vec<(f32, f32, f32)> = Vec::new();
        if e > 0.0 {
            rows.extend((0..=steps.max(1)).map(|k| { let (i, dx, turn) = bow(k); (i, x[0] + dx, -turn) }));
            rows.extend((0..=steps.max(1)).rev().map(|k| { let (i, dx, turn) = bow(k); (i, x[1] - dx, turn) }));
        } else {
            rows.extend([(0.0, x[0], 0.0), (0.0, x[1], 0.0)]);
        }
        self.walls(&line, false, &rows, steps > 1);
        let face = inset(&line, e);
        for (side, at) in [(-1i8, x[0]), (1, x[1])] {
            let holes: Vec<Vec<P>> = cuts.iter().filter(|c| c.side == side || c.side == 0).map(|c| inset(&turned_left(c.line.clone()), -c.edge)).collect();
            self.face(&face, &holes, at, f32::from(side));
        }
        for c in cuts {
            let line = turned_left(c.line.clone());
            let e = c.edge;
            if c.side == 0 {
                self.walls(&line, true, &[(e, x[0], -1.0), (0.0, x[0] + e, 0.0), (0.0, x[1] - e, 0.0), (e, x[1], 1.0)], false);
            } else {
                let (s, top) = (f32::from(c.side), if c.side > 0 { x[1] } else { x[0] });
                self.walls(&line, true, &[(e, top, s), (0.0, top - s * e, 0.0), (0.0, top - s * c.deep, 0.0)], false);
                self.face(&line, &[], top - s * c.deep, s);
            }
        }
    }

    /// A box with its edges taken off.
    pub fn brick(&mut self, mid: V, half: V, edge: f32) {
        self.slab(&oblong((mid[2], mid[1]), (half[2], half[1]), 0.0), [mid[0] - half[0], mid[0] + half[0]], edge, 1, &[]);
    }

    /// Turned about a line along z through (x, y): pairs of z and radius from its back over its outside to its front, and back inside where it is hollow.
    pub fn lathe(&mut self, (x, y): (f32, f32), line: &[P], n: usize) {
        let looks: Vec<P> = line.windows(2).map(|w| { let (dz, dr) = (w[1].0 - w[0].0, w[1].1 - w[0].1); let l = dz.hypot(dr).max(1e-9); (-dr / l, dz / l) }).collect();
        let at = |p: P, k: usize| { let (s, c) = (k as f32 * std::f32::consts::TAU / n as f32).sin_cos(); [x + p.1 * s, y + p.1 * c, p.0] };
        let way = |m: P, k: usize| { let (s, c) = (k as f32 * std::f32::consts::TAU / n as f32).sin_cos(); [m.1 * s, m.1 * c, m.0] };
        let shut = line.first().zip(line.last()).is_some_and(|(a, b)| a == b);
        let many = looks.len();
        for (i, w) in line.windows(2).enumerate() {
            let m = looks[i];
            let soft = |j: Option<usize>| j.map(|j| looks[j]).filter(|o| o.0 * m.0 + o.1 * m.1 > SMOOTH).map_or(m, |o| { let l = (o.0 + m.0).hypot(o.1 + m.1); ((o.0 + m.0) / l, (o.1 + m.1) / l) });
            let (a, b) = (soft(if i > 0 { Some(i - 1) } else if shut { Some(many - 1) } else { None }), soft(if i + 1 < many { Some(i + 1) } else if shut { Some(0) } else { None }));
            let worn = if (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1) < 0.0019 && m.0.abs() > 0.35 && m.0.abs() < 0.94 && m.1 > 0.0 { 1.0 } else { 0.0 };
            for k in 0..n {
                let j = k + 1;
                let j = if j == n { 0 } else { j };
                self.quad([at(w[0], k), at(w[0], j), at(w[1], j), at(w[1], k)], [way(a, k), way(a, j), way(b, j), way(b, k)], worn);
            }
        }
    }

    /// The same about a line from one place to another: pairs are how far from `a` along it, and the radius.
    pub fn turned(&mut self, a: V, b: V, line: &[P], n: usize) {
        let axes = super::solid::frame(sub(b, a), if (b[1] - a[1]).abs() > 0.9 * len(sub(b, a)) { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] });
        self.set(a, axes, |w| w.lathe((0.0, 0.0), line, n));
    }

    /// A round bar with its ends broken.
    pub fn bar(&mut self, a: V, b: V, r: f32, n: usize) {
        let (l, e) = (len(sub(b, a)), (r * 0.18).min(0.0008).min(len(sub(b, a)) * 0.3));
        self.turned(a, b, &[(0.0, 0.0), (0.0, r - e), (e, r), (l - e, r), (l, r - e), (l, 0.0)], n);
    }

    /// A skin over rings that have as many places each, shut at both ends.
    pub fn over(&mut self, rings: &[Vec<V>]) {
        self.over_these(rings, 0.0);
    }

    fn over_these(&mut self, rings: &[Vec<V>], worn: f32) {
        let (m, n) = (rings.len(), rings[0].len());
        let mut own = Work::default();
        let flat = |i: usize, j: usize| {
            let (a, b, c, d) = (rings[i][j], rings[i][(j + 1) % n], rings[i + 1][(j + 1) % n], rings[i + 1][j]);
            way_of(cross(sub(c, a), sub(d, b)))
        };
        let flats: Vec<Vec<V>> = (0..m - 1).map(|i| (0..n).map(|j| flat(i, j)).collect()).collect();
        for (i, j) in (0..m - 1).flat_map(|i| (0..n).map(move |j| (i, j))) {
            let own_way = flats[i][j];
            // The mean of those about a corner that look nearly the same way.
            let corner = |di: usize, dj: usize| {
                let (r, c) = (i + di, (j + dj) % n);
                let mut sum = [0.0; 3];
                for (a, b) in [(r.wrapping_sub(1), (c + n - 1) % n), (r.wrapping_sub(1), c), (r, (c + n - 1) % n), (r, c)] {
                    if a < m - 1 && dot(flats[a][b], own_way) > SMOOTH {
                        sum = add(sum, flats[a][b]);
                    }
                }
                way_of(sum)
            };
            own.raw([rings[i][j], rings[i][(j + 1) % n], rings[i + 1][(j + 1) % n], rings[i + 1][j]], [corner(0, 0), corner(0, 1), corner(1, 1), corner(1, 0)], worn);
        }
        for (r, before) in [(0, true), (m - 1, false)] {
            let ring = &rings[r];
            let mid = mul(ring.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / n as f32);
            for j in 0..n {
                let (a, b) = (ring[j], ring[(j + 1) % n]);
                let (a, b) = if before { (b, a) } else { (a, b) };
                let out = way_of(cross(sub(a, mid), sub(b, mid)));
                own.raw3([mid, a, b], [out; 3], 0.0);
            }
        }
        // Whichever way round the rings were said, the skin looks out.
        let holds: f32 = own.all.iter().map(|t| dot(t.v[0], cross(t.v[1], t.v[2]))).sum();
        if holds < 0.0 {
            own.all.iter_mut().for_each(|t| (t.v, t.n) = ([t.v[0], t.v[2], t.v[1]], [t.n[0], t.n[2], t.n[1]].map(|n| mul(n, -1.0))));
        }
        self.all.append(&mut own.all);
    }

    fn raw3(&mut self, v: [V; 3], n: [V; 3], worn: f32) {
        let out = cross(sub(v[1], v[0]), sub(v[2], v[0]));
        if dot(out, out) > 1e-18 {
            self.all.push(Tri { v, n, worn: [worn; 3] });
        }
    }

    fn raw(&mut self, v: [V; 4], n: [V; 4], worn: f32) {
        self.raw3([v[0], v[1], v[2]], [n[0], n[1], n[2]], worn);
        self.raw3([v[0], v[2], v[3]], [n[0], n[2], n[3]], worn);
    }

    /// A section (aside, up) drawn along a way; `up` is what is above for it, `big` how large it is at each place. Its ends are broken by `edge`.
    pub fn drawn(&mut self, section: &[P], way: &[V], up: V, big: &dyn Fn(usize) -> f32, edge: f32) {
        let n = way.len();
        let ring = |k: usize, by: f32, on: f32| {
            let t = way_of(sub(way[(k + 1).min(n - 1)], way[k.saturating_sub(1)]));
            let side = unit(cross(up, t));
            let over = cross(t, side);
            let o = add(way[k], mul(t, on));
            section.iter().map(|p| add(o, add(mul(side, p.0 * by), mul(over, p.1 * by)))).collect::<Vec<V>>()
        };
        let size = section.iter().map(|p| p.0.abs().max(p.1.abs())).fold(1e-6, f32::max);
        let less = |k: usize| big(k) * (1.0 - edge / size).max(0.05);
        let mut rings = Vec::new();
        if edge > 0.0 {
            rings.push(ring(0, less(0), 0.0));
            rings.push(ring(0, big(0), edge));
        } else {
            rings.push(ring(0, big(0), 0.0));
        }
        rings.extend((1..n - 1).map(|k| ring(k, big(k), 0.0)));
        if edge > 0.0 {
            rings.push(ring(n - 1, big(n - 1), -edge));
            rings.push(ring(n - 1, less(n - 1), 0.0));
        } else {
            rings.push(ring(n - 1, big(n - 1), 0.0));
        }
        self.over(&rings);
    }

    /// A flat or round strip drawn along a way.
    pub fn strip(&mut self, way: &[V], up: V, half: P, r: f32) {
        self.drawn(&oblong((0.0, 0.0), half, r), way, up, &|_| 1.0, (half.0.min(half.1) * 0.3).min(0.0006));
    }

    /// Rounded boxes along z, one behind the other: (z, middle y, half wide, half high, how round).
    pub fn grows(&mut self, x: f32, at: &[(f32, f32, f32, f32, f32)]) {
        let rings: Vec<Vec<V>> = at.iter().map(|s| (0..4).flat_map(|c| {
            // As many places in every corner, however round it is.
            let (sx, sy) = [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)][c];
            let r = s.4.min(s.2).min(s.3);
            (0..=6).map(move |k| {
                let a = (c as f32 + k as f32 / 6.0) * std::f32::consts::FRAC_PI_2;
                [x + sx * (s.2 - r) + r * a.cos(), s.1 + sy * (s.3 - r) + r * a.sin(), s.0]
            })
        }).collect()).collect();
        self.over(&rings);
    }

    /// The teeth of a rail over a gun, as the norm has them: 21.2 mm wide, every 10 mm a slot of 5.2 mm. `top`: how high its teeth are.
    pub fn rail(&mut self, top: f32, z: [f32; 2], half: f32) {
        let wide = half * 1.0;
        let under = half * 0.74;
        let section: Vec<P> = vec![(-under, -0.0095), (under, -0.0095), (under, -0.0058), (wide, -0.0034), (wide, -0.0016), (wide - 0.0017, 0.0), (-wide + 0.0017, 0.0), (-wide, -0.0016), (-wide, -0.0034), (-under, -0.0058)];
        // What is left below the slots, and the teeth.
        let low: Vec<P> = vec![(-under, -0.0095), (under, -0.0095), (under, -0.0058), (wide - 0.0022, -0.0038), (wide - 0.0022, -0.0030), (-wide + 0.0022, -0.0030), (-wide + 0.0022, -0.0038), (-under, -0.0058)];
        self.drawn(&low, &[[0.0, top, z[0] + 0.0004], [0.0, top, z[1] - 0.0004]], [0.0, 1.0, 0.0], &|_| 1.0, 0.0);
        let n = ((z[1] - z[0] + 0.0052) / 0.0100) as usize;
        let from = z[0] + (z[1] - z[0] - (n as f32 * 0.0100 - 0.0052)) * 0.5;
        for k in 0..n {
            let a = from + k as f32 * 0.0100;
            self.drawn(&section, &[[0.0, top, a], [0.0, top, a + 0.0048]], [0.0, 1.0, 0.0], &|_| 1.0, 0.0);
        }
    }

    /// The head of a screw on a side: a low round head with a six-sided hole. `s`: which side.
    pub fn screw(&mut self, s: f32, x: f32, (z, y): P, r: f32) {
        let (high, deep) = (r * 0.42, r * 0.5);
        self.set([0.0; 3], [[s, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, s]], |w| {
            w.slab(&circle((z * s, y), r, 14), [x - 0.0008, x + high], r * 0.22, 1, &[pocket(1, circle((z * s, y), r * 0.52, 6), deep.min(high + 0.0005), 0.0)]);
        });
    }

    /// A pin through it, sunk a little at its ends.
    pub fn pin(&mut self, half: f32, (z, y): P, r: f32) {
        for s in [-1.0f32, 1.0] {
            self.turned([s * (half - 0.002), y, z], [s * (half + 0.002), y, z], &[(0.0, 0.0), (0.0, r), (0.0022, r), (0.0026, r * 0.8), (0.0026, r * 0.5), (0.0022, r * 0.4), (0.0022, 0.0)], 12);
        }
    }
}

impl Work {
    /// The skin of something soft: where `far`, about how far a place is from it, goes through nothing, asked every `cell` metres from `lo` to `hi`. `seam` says
    /// what is marked on it, from 0 to 1.
    pub fn grown(&mut self, lo: V, hi: V, cell: f32, far: &dyn Fn(V) -> f32, seam: &dyn Fn(V) -> f32) {
        const B: usize = 4;
        let n = [0, 1, 2].map(|k| (((hi[k] - lo[k]) / cell) as usize / B + 1) * B + 1);
        let at = |x: usize, y: usize, z: usize| [lo[0] + x as f32 * cell, lo[1] + y as f32 * cell, lo[2] + z as f32 * cell];
        let id = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
        let mut value = vec![1.0f32; n[0] * n[1] * n[2]];
        // Of a block that lies far from the skin its middle says enough.
        for (bz, by, bx) in (0..n[2].div_ceil(B)).flat_map(|z| (0..n[1].div_ceil(B)).flat_map(move |y| (0..n[0].div_ceil(B)).map(move |x| (z, y, x)))) {
            let mid = far(add(at(bx * B, by * B, bz * B), [cell * 1.5; 3]));
            let whole = mid.abs() > cell * 4.6;
            for z in bz * B..((bz + 1) * B).min(n[2]) {
                for y in by * B..((by + 1) * B).min(n[1]) {
                    for x in bx * B..((bx + 1) * B).min(n[0]) {
                        value[id(x, y, z)] = if whole { mid } else { far(at(x, y, z)) };
                    }
                }
            }
        }
        // In each cell through which the skin goes one corner of it, in the middle of where it crosses the edges.
        let mut corner = vec![u32::MAX; value.len()];
        let mut places: Vec<(V, V, f32)> = Vec::new();
        for (z, y, x) in (0..n[2] - 1).flat_map(|z| (0..n[1] - 1).flat_map(move |y| (0..n[0] - 1).map(move |x| (z, y, x)))) {
            let of = |k: usize| value[id(x + (k & 1), y + (k >> 1 & 1), z + (k >> 2))];
            let inside = (0..8).filter(|k| of(*k) < 0.0).count();
            if inside == 0 || inside == 8 {
                continue;
            }
            let (mut sum, mut many) = ([0.0; 3], 0.0);
            for (a, b) in (0..8usize).flat_map(|a| [1usize, 2, 4].map(|s| (a, a | s))).filter(|(a, b)| a != b) {
                let (u, v) = (of(a), of(b));
                if (u < 0.0) != (v < 0.0) {
                    let t = u / (u - v);
                    let p = |k: usize| [(k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32];
                    (sum, many) = (add(sum, lerp(p(a), p(b), t)), many + 1.0);
                }
            }
            let p = add(at(x, y, z), mul(sum, cell / many));
            let e = cell * 0.6;
            let rises = [0, 1, 2].map(|k| { let (mut a, mut b) = (p, p); (a[k], b[k]) = (p[k] + e, p[k] - e); far(a) - far(b) });
            corner[id(x, y, z)] = places.len() as u32;
            places.push((p, way_of(rises), seam(p)));
        }
        for (z, y, x) in (1..n[2] - 1).flat_map(|z| (1..n[1] - 1).flat_map(move |y| (1..n[0] - 1).map(move |x| (z, y, x)))) {
            let here = value[id(x, y, z)] < 0.0;
            for (next, about) in [(id(x + 1, y, z), [(0, 0, 0), (0, 1, 0), (0, 1, 1), (0, 0, 1)]), (id(x, y + 1, z), [(0, 0, 0), (1, 0, 0), (1, 0, 1), (0, 0, 1)]), (id(x, y, z + 1), [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)])] {
                if here == (value[next] < 0.0) {
                    continue;
                }
                let c = about.map(|(a, b, c)| corner[id(x - a, y - b, z - c)] as usize);
                if c.iter().any(|c| *c == u32::MAX as usize) {
                    continue;
                }
                // All of it turned one way by the skin and not by the normals, which may lie askew in a fold.
                let (p, q) = (c.map(|c| places[c]), cross(sub(places[c[2]].0, places[c[0]].0), sub(places[c[3]].0, places[c[1]].0)));
                let out = { let d = sub(at(x, y, z), p[0].0); let k = if next == id(x + 1, y, z) { 0 } else if next == id(x, y + 1, z) { 1 } else { 2 }; let _ = d; q[k] * if here { 1.0 } else { -1.0 } };
                let order = if out >= 0.0 { [0, 1, 2, 3] } else { [0, 3, 2, 1] };
                let o = order.map(|k| p[k]);
                for t in [[0, 1, 2], [0, 2, 3]] {
                    let v = t.map(|k| o[k].0);
                    let flat = cross(sub(v[1], v[0]), sub(v[2], v[0]));
                    if dot(flat, flat) > 1e-20 {
                        self.all.push(Tri { v, n: t.map(|k| o[k].1), worn: t.map(|k| o[k].2) });
                    }
                }
            }
        }
    }
}

/// Parts an outline with holes into pieces of three corners.
fn parted(line: &[P], holes: &[Vec<P>]) -> Vec<[P; 3]> {
    type D = (f64, f64);
    let wide = |l: &[P]| l.iter().map(|p| (f64::from(p.0), f64::from(p.1))).collect::<Vec<D>>();
    let turn = |a: D, b: D, c: D| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let mut all = wide(line);
    let near = |a: &D, b: &D| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1e-6;
    all.dedup_by(|a, b| near(a, b));
    while all.len() > 1 && near(&all[0], &all[all.len() - 1]) {
        all.pop();
    }
    let mut inner: Vec<Vec<D>> = holes.iter().map(|h| { let mut h = wide(&turned_left(h.clone())); h.reverse(); h }).collect();
    let far = |h: &Vec<D>| h.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    inner.sort_by(|a, b| far(b).total_cmp(&far(a)));
    // A hole is opened to the outline by a cut to the nearest corner that is seen from it.
    while !inner.is_empty() {
        let h = inner.remove(0);
        let crosses = |p: D, q: D, l: &[D]| (0..l.len()).any(|i| {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            if [a, b].iter().any(|v| *v == p || *v == q) {
                return false;
            }
            turn(p, q, a) * turn(p, q, b) <= 0.0 && turn(a, b, p) * turn(a, b, q) <= 0.0
        });
        let mut ways: Vec<(f64, usize, usize)> = (0..h.len()).flat_map(|i| (0..all.len()).map(move |j| (i, j))).map(|(i, j)| ((h[i].0 - all[j].0).powi(2) + (h[i].1 - all[j].1).powi(2), i, j)).collect();
        ways.sort_by(|a, b| a.0.total_cmp(&b.0));
        // At a corner that is there twice the cut has to lie within it.
        let within = |j: usize, q: D| { let n = all.len(); let (a, p, b) = (all[(j + n - 1) % n], all[j], all[(j + 1) % n]); if turn(a, p, b) >= 0.0 { turn(a, p, q) >= 0.0 && turn(p, b, q) >= 0.0 } else { turn(a, p, q) >= 0.0 || turn(p, b, q) >= 0.0 } };
        let Some((_, i, j)) = ways.into_iter().find(|(_, i, j)| within(*j, h[*i]) && !crosses(h[*i], all[*j], &all) && !crosses(h[*i], all[*j], &h) && !inner.iter().any(|o| crosses(h[*i], all[*j], o))) else { continue };
        let cut: Vec<D> = (0..=h.len()).map(|k| h[(i + k) % h.len()]).chain([all[j]]).collect();
        all.splice(j + 1..j + 1, cut);
    }
    let mut out = Vec::with_capacity(all.len());
    while all.len() > 3 {
        let n = all.len();
        // The ear with the best shape: thin ones make bad skins.
        let ear = (0..n).filter_map(|i| {
            let (a, p, b) = (all[(i + n - 1) % n], all[i], all[(i + 1) % n]);
            let big = turn(a, p, b);
            if big <= 1e-16 {
                return None;
            }
            let inside = all.iter().any(|q| *q != a && *q != p && *q != b && turn(a, p, *q) >= 0.0 && turn(p, b, *q) >= 0.0 && turn(b, a, *q) >= 0.0);
            let long = (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2);
            (!inside).then_some((i, long))
        }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|e| e.0);
        let i = ear.unwrap_or_else(|| (0..n).min_by(|i, j| { let t = |i: usize| turn(all[(i + n - 1) % n], all[i], all[(i + 1) % n]).abs(); t(*i).total_cmp(&t(*j)) }).unwrap_or(0));
        if ear.is_some() {
            out.push([all[(i + n - 1) % n], all[i], all[(i + 1) % n]]);
        }
        all.remove(i);
    }
    if all.len() == 3 {
        out.push([all[0], all[1], all[2]]);
    }
    out.into_iter().map(|t| t.map(|p| (p.0 as f32, p.1 as f32))).collect()
}

/// A bow from one place to another through a third that draws it.
pub fn arch(a: V, pull: V, b: V, n: usize) -> Vec<V> {
    (0..=n).map(|k| { let t = k as f32 / n as f32; lerp(lerp(a, pull, t), lerp(pull, b, t), t) }).collect()
}

/// How full of matter the room about a gun is, in two grades: that says how little of the sky comes into a corner, and where an edge stands out.
pub struct Air {
    lo: V,
    n: [usize; 3],
    near: Vec<u8>,
    wide: Vec<u8>,
}

impl std::fmt::Debug for Air {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Air of {:?} cells", self.n)
    }
}

const CELL: f32 = 0.0028;
/// So many cells of nothing about it.
const ROOM: usize = 6;

impl Air {
    pub fn about<'a>(forms: impl Iterator<Item = &'a Form> + Clone) -> Self {
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for f in forms.clone() {
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(f.lo[k]), hi[k].max(f.hi[k]));
            }
        }
        let lo = lo.map(|v| v - ROOM as f32 * CELL);
        let n = [0, 1, 2].map(|k| ((hi[k] - lo[k]) / CELL) as usize + ROOM + 1);
        let mut full = vec![0i8; n[0] * n[1] * n[2]];
        for f in forms {
            // Along lines across it: in at a skin that looks left, out at one that looks right.
            let mut turns = vec![0i8; full.len()];
            for t in &f.flats {
                let c = [t.a, add(t.a, t.u), add(t.a, t.v)];
                let (y, z) = (c.map(|p| (p[1] - lo[1]) / CELL), c.map(|p| (p[2] - lo[2]) / CELL));
                let size = (y[1] - y[0]) * (z[2] - z[0]) - (z[1] - z[0]) * (y[2] - y[0]);
                if size.abs() < 1e-6 {
                    continue;
                }
                let range = |v: [f32; 3]| ((v[0].min(v[1]).min(v[2]) - 0.5).ceil().max(0.0) as usize, (v[0].max(v[1]).max(v[2]) - 0.5).floor().max(0.0) as usize);
                let ((y0, y1), (z0, z1)) = (range(y), range(z));
                for (j, k) in (y0..=y1).flat_map(|j| (z0..=z1).map(move |k| (j, k))) {
                    // A hair aside, so that a line never runs along an edge.
                    let (p, q) = (j as f32 + 0.5003, k as f32 + 0.5007);
                    let b = ((p - y[0]) * (z[2] - z[0]) - (q - z[0]) * (y[2] - y[0])) / size;
                    let c2 = ((y[1] - y[0]) * (q - z[0]) - (z[1] - z[0]) * (p - y[0])) / size;
                    if b < 0.0 || c2 < 0.0 || b + c2 > 1.0 {
                        continue;
                    }
                    let x = (t.a[0] + t.u[0] * b + t.v[0] * c2 - lo[0]) / CELL;
                    let i = ((x + 0.5) as usize).min(n[0] - 1);
                    turns[(k * n[1] + j) * n[0] + i] += if size > 0.0 { -1 } else { 1 };
                }
            }
            for line in turns.chunks_mut(n[0]) {
                for i in 1..line.len() {
                    line[i] += line[i - 1];
                }
            }
            full.iter_mut().zip(&turns).for_each(|(a, b)| *a = (*a).max(i8::from(*b > 0)));
        }
        let first: Vec<u8> = full.iter().map(|v| if *v > 0 { 255 } else { 0 }).collect();
        let near = spread(&first, n, 1);
        let near = spread(&near, n, 1);
        let wide = spread(&near, n, 3);
        Air { lo, n, near, wide }
    }

    fn read(&self, of: &[u8], p: V) -> f32 {
        let q = [0, 1, 2].map(|k| (p[k] - self.lo[k]) / CELL - 0.5);
        if (0..3).any(|k| q[k] < 0.0 || q[k] >= (self.n[k] - 1) as f32) {
            return 0.0;
        }
        let i = q.map(|v| v as usize);
        let [u, v, w] = [0, 1, 2].map(|k| q[k] - i[k] as f32);
        let at = (i[2] * self.n[1] + i[1]) * self.n[0] + i[0];
        let (up, on) = (self.n[0], self.n[0] * self.n[1]);
        let line = |k: usize| f32::from(of[k]) * (1.0 - u) + f32::from(of[k + 1]) * u;
        let flat = |k: usize| line(k) * (1.0 - v) + line(k + up) * v;
        (flat(at) * (1.0 - w) + flat(at + on) * w) / 255.0
    }

    /// Whether a place lies in this room: farther out nothing is felt of what is in it.
    fn holds(&self, p: V) -> bool {
        (0..3).all(|k| { let q = (p[k] - self.lo[k]) / CELL; q > 1.0 && q < self.n[k] as f32 - 1.0 })
    }

    /// How full it is close about a place, and within a hand's breadth.
    pub fn near(&self, p: V) -> f32 {
        self.read(&self.near, p)
    }

    pub fn wide(&self, p: V) -> f32 {
        self.read(&self.wide, p)
    }
}

/// The mean of what lies so many cells about each.
fn spread(of: &[u8], n: [usize; 3], r: usize) -> Vec<u8> {
    let mut a: Vec<u8> = of.to_vec();
    for (step, many) in [(1, n[0]), (n[0], n[1]), (n[0] * n[1], n[2])] {
        let mut b = vec![0u8; a.len()];
        let mut line = vec![0u32; many + 1];
        for from in (0..a.len()).filter(|i| (i / step) % many == 0) {
            for k in 0..many {
                line[k + 1] = line[k] + u32::from(a[from + k * step]);
            }
            for k in 0..many {
                let (lo, hi) = (k.saturating_sub(r), (k + r + 1).min(many));
                b[from + k * step] = ((line[hi] - line[lo]) / (2 * r as u32 + 1)) as u8;
            }
        }
        a = b;
    }
    a
}

/// The same air for everything of one gun: the heaps of matter in it, each set off by so much.
#[derive(Clone, Debug, Default)]
pub struct Airs {
    pub all: Vec<(std::sync::Arc<Air>, V)>,
}

impl Airs {
    /// How much of the sky comes to a place with this skin (1: all of it), and how much it stands out (above 0) or lies in a corner (below).
    pub fn at(&self, p: V, n: V) -> (f32, f32) {
        if self.all.is_empty() {
            return (1.0, 0.0);
        }
        let (mut close, mut off, mut far) = (0.0f32, 0.0f32, 0.0f32);
        for (air, by) in &self.all {
            let q = sub(p, *by);
            if !air.holds(q) {
                continue;
            }
            close += air.near(q);
            off += air.near(add(q, mul(n, 0.0050)));
            far += air.wide(add(q, mul(n, 0.0125)));
        }
        let shut = 1.15 * (off - 0.09).max(0.0) + 1.25 * (far - 0.06).max(0.0);
        ((1.0 - shut).clamp(0.12, 1.0), (0.47 - close.min(1.0)) * 2.0)
    }

    /// How much of a light that comes softly out of one way is left here by what stands before it, as on a grey day: no edge, only darker and lighter.
    pub fn towards(&self, p: V, way: V) -> f32 {
        let mut full = 0.0;
        for (air, by) in &self.all {
            let q = sub(p, *by);
            full += 0.45 * air.near(add(q, mul(way, 0.0075))) + 0.75 * air.wide(add(q, mul(way, 0.0180))) + 0.75 * air.wide(add(q, mul(way, 0.0340)));
        }
        (1.0 - 1.15 * (full - 0.10).max(0.0)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of a shut skin that looks out everywhere the volume says what is in it; it is counted from a place aside, so that a hole would show.
    fn holds(f: &Form) -> f32 {
        f.flats.iter().map(|t| { let a = sub(t.a, [3.0, 2.0, 1.0]); dot(a, cross(t.u, t.v)) / 6.0 }).sum()
    }

    fn made(make: impl FnOnce(&mut Work)) -> Form {
        let mut w = Work::default();
        make(&mut w);
        w.done()
    }

    #[test]
    fn a_plate_with_holes_and_pockets_holds_what_is_left_of_it() {
        let box_of = |cuts: &[Cut]| made(|w| w.slab(&[(0.0, 0.0), (0.2, 0.0), (0.2, 0.1), (0.0, 0.1)], [-0.01, 0.01], 0.0, 1, cuts));
        assert!((holds(&box_of(&[])) - 4e-4).abs() < 2e-7);
        let square = |z: f32| oblong((z, 0.05), (0.01, 0.01), 0.0);
        assert!((holds(&box_of(&[through(square(0.05), 0.0), through(square(0.1), 0.0), pocket(1, square(0.15), 0.005, 0.0)])) - (4e-4 - 2.0 * 8e-6 - 2e-6)).abs() < 2e-7);
        let holed = box_of(&[through(square(0.05), 0.001), pocket(-1, square(0.15), 0.005, 0.001)]);
        assert!(holed.meets([1.0, 0.05, 0.05], [-1.0, 0.0, 0.0], f32::INFINITY).is_none(), "one sees through the hole");
        let (t, n, _) = holed.meets([-1.0, 0.05, 0.15], [1.0, 0.0, 0.0], f32::INFINITY).expect("the floor of the pocket");
        assert!((t - 0.995).abs() < 1e-5 && n[0] < -0.99);
    }

    #[test]
    fn what_is_turned_and_drawn_is_shut_and_looks_out() {
        let tube = made(|w| w.lathe((0.0, 0.0), &[(0.0, 0.01), (0.0, 0.02), (0.1, 0.02), (0.1, 0.01), (0.0, 0.01)], 64));
        let right = std::f32::consts::PI * (4e-4 - 1e-4) * 0.1;
        assert!((holds(&tube) / right - 1.0).abs() < 0.01, "{}", holds(&tube) / right);
        assert!(tube.meets([0.0, 0.0, -1.0], [0.0, 0.0, 1.0], f32::INFINITY).is_none());
        let bow = made(|w| w.strip(&arch([0.0; 3], [0.0, -0.05, 0.05], [0.0, 0.0, 0.1], 8), [1.0, 0.0, 0.0], (0.002, 0.005), 0.001));
        assert!(holds(&bow) > 0.0);
        for f in [&tube, &bow] {
            for k in 0..f.pieces() {
                let (p, n) = f.some(k);
                let hit = f.meets(add(p, mul(n, 1e-4)), mul(n, -1.0), f32::INFINITY).expect("its own skin");
                assert!((hit.0 - 1e-4).abs() < 2e-5 && dot(hit.1, n) > 0.5);
            }
        }
    }

    #[test]
    fn a_corner_gets_less_of_the_sky_and_an_edge_stands_out() {
        let step = made(|w| w.slab(&[(0.0, 0.0), (0.1, 0.0), (0.1, 0.02), (0.05, 0.02), (0.05, 0.06), (0.0, 0.06)], [-0.03, 0.03], 0.0, 1, &[]));
        let airs = Airs { all: vec![(std::sync::Arc::new(Air::about([&step].into_iter())), [0.0; 3])] };
        let up = [0.0, 1.0, 0.0];
        let (open, flat) = airs.at([0.0, 0.02, 0.080], up);
        let (shut, corner) = airs.at([0.0, 0.02, 0.052], up);
        let (_, edge) = airs.at([0.0, 0.06, 0.050], up);
        assert!(open > 0.9 && shut < 0.8 && flat.abs() < 0.25 && corner < -0.2 && edge > 0.3, "{open} {shut} {flat} {corner} {edge}");
    }
}
