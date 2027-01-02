//! The bodies of the four guns as forms (form.rs), each a design of our own within its class and nobody's mark on it: a 5.56 mm carbine whose gas drives a
//! short piston, a 7.62x39 rifle of pressed steel and wood with a rail on its left side, a .45 submachine gun of plastic with a stock that folds, and a
//! 7.62x51 rifle of milled steel that fires single rounds.
//!
//! How long they are was read on 2027-01-01 off public tables (encyclopaedias and data sheets of the makes such guns are known by): carbines of this kind are
//! 804 to 900 mm long with a barrel of 368, rifles of the second kind 880 with 415 and sights 378 apart, the third 450 folded and 690 with 200, the fourth
//! about 1090 with 533 and sights 553 apart. Rails: MIL-STD-1913, a slot of 5.2 mm every 10 mm, 21.2 wide. Where the muzzle, the magazine, the grip and the
//! fore end are is given by the rules and the hands (people.rs, persons.rs), and what the tables say gives way to that by a few hundredths.
//! The smaller measures are assumed from how such guns look.
//!
//! The frame is that of rifles.rs: x to its right, y up, z the way it points; the middle of the bore is 6 mm up.

use std::sync::{Arc, OnceLock};

use super::form::{bowed, circle, oblong, pocket, through, Air, Cut, Form, Work, P};
use super::people::MUZZLE;
use super::solid::{add, lerp, mul, V};

pub const BORE: f32 = 0.006;
/// How high the teeth of every rail over a gun are: there sights stand.
pub const RAIL_TOP: f32 = 0.0415;

/// What a part is made of. What colour that is the owner says (rifles.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dress {
    Upper,
    Lower,
    Steel,
    Blued,
    Bright,
    /// Plastic in the colour of this gun, and where the hand holds it.
    Shell,
    Hold,
    Wood,
    Pad,
    Hole,
    /// A little paint: where a lever points.
    White,
    Red,
    /// What is fixed to guns is black, or grey where it is steel.
    Black,
    Grey,
    Lens,
}

/// Whether it is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Always,
    /// Nothing is fixed above it, so that its own sights stand, or something is.
    Bare,
    Sighted,
    /// Nothing is fixed to its muzzle.
    Open,
    /// Something is, and under it goes on what its own end hides.
    Closed,
    /// A lamp burns, or does not.
    Lit,
    Unlit,
    /// What lies behind his hand: the camera on his own chest has it too near the glass.
    Stock,
}

/// What of it moves when it fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    Still,
    Bolt,
    /// A handle that is pulled to draw the bolt and stays where it is when the gun fires.
    Handle,
}

pub struct Piece {
    pub form: Arc<Form>,
    pub dress: Dress,
    /// It is drawn while a point of the picture is no wider than this, in metres.
    pub until: f32,
    pub when: When,
    pub goes: Goes,
}

pub struct Body {
    pub pieces: Vec<Piece>,
    /// Of what is always there, and of what is there only while nothing is fixed over it, or only when something is.
    pub air: Arc<Air>,
    pub bare: Option<Arc<Air>>,
    pub sighted: Option<Arc<Air>>,
}

/// Parts while they are made.
#[derive(Default)]
pub(super) struct Shop {
    pieces: Vec<Piece>,
}

/// Until how wide a point: always while a gun is drawn in detail, a few steps away, in the hand.
pub(super) const FAR: f32 = 1.0;
pub(super) const MID: f32 = 0.0050;
pub(super) const NEAR: f32 = 0.0026;

impl Shop {
    pub fn when(&mut self, dress: Dress, until: f32, when: When, goes: Goes, make: impl FnOnce(&mut Work)) {
        let mut w = Work::default();
        make(&mut w);
        if !w.is_empty() {
            self.pieces.push(Piece { form: Arc::new(w.done()), dress, until, when, goes });
        }
    }

    pub fn of(&mut self, dress: Dress, until: f32, make: impl FnOnce(&mut Work)) {
        self.when(dress, until, When::Always, Goes::Still, make);
    }

    pub fn done(self) -> Body {
        let air = |of: &dyn Fn(When) -> bool| {
            let some: Vec<&Form> = self.pieces.iter().filter(|p| of(p.when) && p.dress != Dress::Lens).map(|p| &*p.form).collect();
            (!some.is_empty()).then(|| Arc::new(Air::about(some.into_iter())))
        };
        let (bare, sighted) = (air(&|w| w == When::Bare), air(&|w| w == When::Sighted));
        Body { air: air(&|w| !matches!(w, When::Bare | When::Sighted)).expect("something is always there"), bare, sighted, pieces: self.pieces }
    }
}

/// A soft line through places, so many pieces between two of them.
pub(super) fn through_these(at: &[V], each: usize) -> Vec<V> {
    let n = at.len();
    let mut out = Vec::with_capacity(n * each);
    for k in 0..n - 1 {
        let (a, b, c, d) = (at[k.saturating_sub(1)], at[k], at[k + 1], at[(k + 2).min(n - 1)]);
        for i in 0..each {
            let t = i as f32 / each as f32;
            out.push([0, 1, 2].map(|j| 0.5 * (2.0 * b[j] + (c[j] - a[j]) * t + (2.0 * a[j] - 5.0 * b[j] + 4.0 * c[j] - d[j]) * t * t + (3.0 * b[j] - a[j] - 3.0 * c[j] + d[j]) * t * t * t)));
        }
    }
    out.push(at[n - 1]);
    out
}

/// A strip of metal bent in the plane of the gun: (z, y) of its places, thick and half wide.
pub(super) fn bent(w: &mut Work, x: f32, at: &[P], half: P, each: usize) {
    let way = through_these(&at.iter().map(|p| [x, p.1, p.0]).collect::<Vec<V>>(), each);
    w.strip(&way, [1.0, 0.0, 0.0], half, half.0 * 0.8);
}

/// The frame of a plate that lies flat: its outline is (z, x), and it is as thick as it says upwards.
pub(super) const FLAT: [V; 3] = [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
/// The same for what stands across: its outline is (x, y), thick along z.
pub(super) const ACROSS: [V; 3] = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];

fn mirrored(s: f32) -> [V; 3] {
    [[s, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

/// A plate of a fore end: its outer side goes from one place of the section to the next.
fn panel(w: &mut Work, z: [f32; 2], p: P, q: P, thick: f32, cuts: &[Cut]) {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let l = dx.hypot(dy);
    let (along, mid) = ([dx / l, dy / l, 0.0], [(p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0, 0.0]);
    // Away from the middle of the fore end.
    let out = [along[1], -along[0], 0.0];
    let out = if out[0] * mid[0] + out[1] * (mid[1] - BORE) < 0.0 { mul(out, -1.0) } else { out };
    w.set(mid, [out, along, [0.0, 0.0, 1.0]], |w| w.slab(&[(z[0], -l / 2.0), (z[1], -l / 2.0), (z[1], l / 2.0), (z[0], l / 2.0)], [-thick, 0.0], 0.0, 1, cuts));
}

/// Steel rings about the front sight and its post, set at a place on the rail.
fn front_post(s: &mut Shop, z: f32, foot: f32, high: f32) {
    s.when(Dress::Steel, MID, When::Bare, Goes::Still, |w| {
        w.slab(&bowed(&[(z - 0.013, foot, 0.0), (z + 0.013, foot, 0.0), (z + 0.007, high - 0.008, 0.003), (z - 0.007, high - 0.008, 0.003)]), [-0.0085, 0.0085], 0.0012, 1, &[through(oblong((z, (foot + high) / 2.0 - 0.003), (0.0032, 0.0032), 0.002), 0.0005)]);
        w.lathe((0.0, high), &[(z - 0.005, 0.0080), (z - 0.005, 0.0098), (z + 0.005, 0.0098), (z + 0.005, 0.0080), (z - 0.005, 0.0080)], 24);
        w.bar([0.0, high - 0.010, z], [0.0, high + 0.0006, z], 0.0011, 8);
        w.screw(1.0, 0.0085, (z, foot + 0.004), 0.0030);
    });
}

/// A hole between two ears to look through.
fn rear_hole(s: &mut Shop, z: f32, foot: f32, high: f32) {
    s.when(Dress::Steel, MID, When::Bare, Goes::Still, |w| {
        w.slab(&bowed(&[(z - 0.014, foot, 0.0), (z + 0.014, foot, 0.0), (z + 0.012, foot + 0.007, 0.002), (z - 0.012, foot + 0.007, 0.002)]), [-0.0106, 0.0106], 0.0010, 1, &[]);
        w.lathe((0.0, high), &[(z - 0.0025, 0.0016), (z - 0.0010, 0.0016), (z - 0.0010, 0.0052), (z - 0.0025, 0.0060), (z + 0.0025, 0.0060), (z + 0.0025, 0.0022), (z - 0.0025, 0.0016)], 20);
        w.twice(|w, s| w.slab(&bowed(&[(z - 0.008, foot + 0.004, 0.0), (z + 0.008, foot + 0.004, 0.0), (z + 0.005, high + 0.006, 0.003), (z - 0.005, high + 0.006, 0.003)]), [s * 0.0085 - 0.0011, s * 0.0085 + 0.0011], 0.0004, 1, &[]));
        w.brick([0.0, (foot + high) / 2.0, z], [0.0042, (high - foot) / 2.0 - 0.003, 0.0016], 0.0003);
        w.turned([0.0108, foot + 0.0045, z], [0.020, foot + 0.0045, z], &[(0.0, 0.0), (0.0, 0.0046), (0.0030, 0.0050), (0.0048, 0.0042), (0.0048, 0.0)], 14);
    });
}

/// A cage before the muzzle: two rings and bars between them, and the dark of the bore.
fn cage(s: &mut Shop, [from, to]: [f32; 2], r: f32, bars: usize, part: f32, when: When) {
    let bore = r * 0.56;
    s.when(Dress::Steel, FAR, when, Goes::Still, |w| {
        let (a, b) = (from + (to - from) * 0.26, to - 0.0055);
        w.lathe((0.0, BORE), &[(from, 0.0), (from, r - 0.0012), (from + 0.0012, r), (a, r), (a, 0.0)], 20);
        w.lathe((0.0, BORE), &[(b, bore), (b, r), (to - 0.0010, r), (to, r - 0.0010), (to, bore), (b, bore)], 20);
        let half = std::f32::consts::PI / bars as f32 * part;
        for k in 0..bars {
            let mid = k as f32 * std::f32::consts::TAU / bars as f32 + std::f32::consts::FRAC_PI_2;
            let arc = |r: f32, t: f32| ((mid + half * t).cos() * r, (mid + half * t).sin() * r);
            let section: Vec<P> = [-1.0, -0.33, 0.33, 1.0].iter().map(|t| arc(r, *t)).chain([1.0, 0.0, -1.0].iter().map(|t| arc(bore, *t))).collect();
            w.drawn(&section, &[[0.0, BORE, a - 0.0005], [0.0, BORE, b + 0.0005]], [0.0, 1.0, 0.0], &|_| 1.0, 0.0);
        }
    });
    s.when(Dress::Hole, MID, when, Goes::Still, |w| w.bar([0.0, BORE, from + (to - from) * 0.26], [0.0, BORE, from + (to - from) * 0.26 + 0.0004], 0.0038, 10));
}

/// Little heads of rivets on both sides.
fn rivets(w: &mut Work, half: f32, at: &[(f32, f32, f32)]) {
    for (z, y, r) in at {
        w.twice(|w, s| w.turned([s * (half - 0.0005), *y, *z], [s * (half + 0.002), *y, *z], &[(0.0, 0.0), (0.0, *r), (0.0007, *r), (0.0012, r * 0.75), (0.0014, r * 0.35), (0.0014, 0.0)], 10));
    }
}

/// The body of this gun, made when it is first looked at.
pub fn body(gun: usize) -> &'static Body {
    static ALL: [OnceLock<Body>; 4] = [OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new()];
    ALL[gun % 4].get_or_init(|| {
        let mut s = Shop::default();
        match gun % 4 {
            0 => carbine(&mut s),
            1 => pressed(&mut s),
            2 => short(&mut s),
            _ => long(&mut s),
        }
        s.done()
    })
}

fn carbine(s: &mut Shop) {
    use Dress::*;
    let end = MUZZLE[0];
    s.of(Upper, FAR, |w| {
        w.slab(&bowed(&[(-0.071, -0.0070, 0.0), (0.137, -0.0070, 0.0), (0.137, 0.0340, 0.002), (-0.060, 0.0340, 0.004), (-0.071, 0.0285, 0.004)]), [-0.0147, 0.0147], 0.0056, 5, &[
            pocket(1, oblong((0.062, 0.0135), (0.0335, 0.0078), 0.003), 0.0070, 0.0005),
            pocket(-1, bowed(&[(-0.050, 0.0085, 0.002), (0.108, 0.0085, 0.002), (0.108, 0.0185, 0.002), (-0.036, 0.0185, 0.002)]), 0.0011, 0.0010),
        ]);
        w.rail(RAIL_TOP, [-0.068, 0.1365], 0.0106);
        // A wedge that turns cases away, and the seat of the knob behind it.
        w.slab(&bowed(&[(0.008, 0.0045, 0.002), (0.027, 0.0045, 0.001), (0.027, 0.0215, 0.001), (0.019, 0.0240, 0.003)]), [0.0130, 0.0212], 0.0026, 3, &[]);
        w.turned([0.0110, 0.0120, -0.024], [0.0230, 0.0165, -0.043], &[(0.0, 0.0), (0.0, 0.0074), (0.0145, 0.0074), (0.0155, 0.0064), (0.0155, 0.0)], 18);
    });
    s.of(Steel, MID, |w| {
        w.turned([0.0195, 0.0152, -0.0375], [0.0262, 0.0177, -0.0481], &[(0.0, 0.0), (0.0, 0.0052), (0.0060, 0.0052), (0.0066, 0.0062), (0.0098, 0.0062), (0.0108, 0.0050), (0.0108, 0.0)], 16);
        // The lid of the port hangs open from its rod.
        w.slab(&oblong((0.062, 0.0006), (0.0325, 0.0050), 0.0012), [0.0150, 0.0162], 0.0004, 1, &[]);
        w.bar([0.0158, 0.0058, 0.025], [0.0158, 0.0058, 0.099], 0.0013, 8);
        w.brick([0.0166, 0.0000, 0.062], [0.0010, 0.0018, 0.0050], 0.0004);
    });
    s.when(Bright, MID, When::Always, Goes::Bolt, |w| {
        let (a, b) = (0.0285, 0.0945);
        w.lathe((0.0, 0.0135), &[(a, 0.0), (a, 0.0118), (a + 0.030, 0.0118), (a + 0.031, 0.0108), (a + 0.046, 0.0108), (a + 0.047, 0.0114), (b - 0.010, 0.0114), (b - 0.009, 0.0092), (b, 0.0092), (b, 0.0)], 24);
        w.brick([0.0100, 0.0135, 0.085], [0.0022, 0.0022, 0.0060], 0.0004);
    });
    // The handle at its back, a T from above, with a latch on its left.
    s.when(Lower, MID, When::Always, Goes::Handle, |w| {
        w.set([0.0, 0.0, 0.0], FLAT, |w| w.slab(&bowed(&[(-0.0885, -0.0205, 0.0025), (-0.0785, -0.0215, 0.0025), (-0.0770, -0.0125, 0.002), (-0.0690, -0.0068, 0.002), (-0.0690, 0.0068, 0.002), (-0.0770, 0.0125, 0.002), (-0.0785, 0.0215, 0.0025), (-0.0885, 0.0205, 0.0025), (-0.0860, 0.0, 0.03)]), [0.0262, 0.0332], 0.0013, 2, &[]));
        for k in 0..4 {
            w.twice(|w, s| w.brick([s * (0.0135 + 0.0020 * k as f32), 0.0297, -0.0882], [0.0006, 0.0030, 0.0010], 0.0003));
        }
    });
    s.when(Steel, NEAR, When::Always, Goes::Handle, |w| {
        w.set([0.0; 3], FLAT, |w| w.slab(&bowed(&[(-0.0850, -0.0220, 0.002), (-0.0770, -0.0222, 0.001), (-0.0750, -0.0140, 0.002), (-0.0790, -0.0125, 0.001)]), [0.0275, 0.0320], 0.0008, 1, &[]));
    });
    s.of(Lower, FAR, |w| {
        w.slab(&bowed(&[(-0.071, 0.0030, 0.0), (-0.071, -0.0095, 0.004), (-0.058, -0.0190, 0.007), (-0.040, -0.0255, 0.003), (0.062, -0.0255, 0.0), (0.134, -0.0255, 0.0), (0.134, 0.0030, 0.0)]), [-0.0112, 0.0112], 0.0016, 3, &[
            pocket(-1, bowed(&[(-0.034, -0.0035, 0.002), (0.044, -0.0035, 0.002), (0.044, -0.0070, 0.001), (-0.034, -0.0070, 0.001)]), 0.0008, 0.0007),
        ]);
        let field = |s: i8| pocket(s, bowed(&[(0.0690, -0.0075, 0.003), (0.1255, -0.0075, 0.003), (0.1255, -0.0330, 0.003), (0.0700, -0.0345, 0.003)]), 0.0011, 0.0008);
        w.slab(&bowed(&[(0.0600, 0.0010, 0.002), (0.1345, 0.0010, 0.002), (0.1350, -0.0395, 0.001), (0.0605, -0.0430, 0.001)]), [-0.0150, 0.0150], 0.0024, 3, &[field(-1), field(1)]);
        w.slab(&bowed(&[(0.0585, -0.0370, 0.001), (0.1365, -0.0335, 0.001), (0.1368, -0.0400, 0.001), (0.0588, -0.0438, 0.001)]), [-0.0163, 0.0163], 0.0014, 2, &[]);
        // Lugs about the two pins that hold the halves together, and a fence about the release of the magazine.
        w.turned([-0.0130, -0.0075, -0.0470], [0.0130, -0.0075, -0.0470], &[(0.0, 0.0), (0.0, 0.0062), (0.0010, 0.0070), (0.0250, 0.0070), (0.0260, 0.0062), (0.0260, 0.0)], 20);
        w.turned([-0.0160, -0.0030, 0.1240], [0.0160, -0.0030, 0.1240], &[(0.0, 0.0), (0.0, 0.0056), (0.0010, 0.0064), (0.0310, 0.0064), (0.0320, 0.0056), (0.0320, 0.0)], 20);
        bent(w, 0.0128, &[(0.0440, -0.0040), (0.0420, -0.0130), (0.0450, -0.0225), (0.0570, -0.0235)], (0.0011, 0.0018), 4);
        // The guard before the trigger.
        bent(w, 0.0, &[(0.0605, -0.0250), (0.0590, -0.0400), (0.0520, -0.0500), (0.0340, -0.0530), (0.0120, -0.0520), (0.0000, -0.0450), (-0.0060, -0.0270)], (0.0016, 0.0046), 5);
    });
    s.of(Steel, MID, |w| {
        w.pin(0.0130, (-0.0470, -0.0075), 0.0034);
        w.pin(0.0160, (0.1240, -0.0030), 0.0034);
        // The trigger.
        bent(w, 0.0, &[(0.0180, -0.0230), (0.0200, -0.0330), (0.0240, -0.0415), (0.0315, -0.0490)], (0.0022, 0.0031), 4);
    });
    s.of(Steel, NEAR, |w| {
        for p in [(0.0060, -0.0125), (0.0285, -0.0110)] {
            w.pin(0.0112, p, 0.0020);
        }
        w.pin(0.0150, (0.0650, -0.0045), 0.0013);
        // The selector on both sides, the catch of the bolt, the release of the magazine.
        w.twice(|w, s| w.set([0.0; 3], mirrored(s), |w| {
            w.turned([0.0105, -0.0108, -0.0180], [0.0140, -0.0108, -0.0180], &[(0.0, 0.0), (0.0, 0.0058), (0.0030, 0.0058), (0.0035, 0.0050), (0.0035, 0.0)], 18);
            w.slab(&bowed(&[(-0.0215, -0.0140, 0.002), (-0.0205, -0.0070, 0.003), (0.0000, -0.0060, 0.002), (0.0045, -0.0078, 0.0015), (0.0030, -0.0108, 0.001), (-0.0100, -0.0125, 0.003)]), [0.0132, 0.0165], 0.0010, 2, &[]);
        }));
        w.slab(&bowed(&[(0.0480, 0.0000, 0.0015), (0.0570, 0.0000, 0.0015), (0.0575, -0.0100, 0.002), (0.0560, -0.0215, 0.0015), (0.0475, -0.0215, 0.0015), (0.0485, -0.0110, 0.002)]), [-0.0158, -0.0112], 0.0011, 2, &[]);
        for k in 0..4 {
            w.brick([-0.0158, -0.0028 - 0.0018 * k as f32, 0.0528], [0.0006, 0.0005, 0.0034], 0.0002);
        }
        w.slab(&oblong((0.0510, -0.0150), (0.0042, 0.0052), 0.0015), [0.0105, 0.0146], 0.0008, 1, &[]);
        w.slab(&oblong((0.0500, -0.0300), (0.0030, 0.0040), 0.001), [-0.0135, -0.0095], 0.0008, 1, &[]);
    });
    s.of(White, NEAR * 0.55, |w| {
        w.twice(|w, s| {
            w.slab(&oblong((0.0095, -0.0165), (0.0021, 0.0008), 0.0005), [s * 0.01125 - 0.0001, s * 0.01125 + 0.0001], 0.0, 1, &[]);
            w.slab(&circle((-0.0290, -0.0108), 0.0009, 10), [s * 0.01125 - 0.0001, s * 0.01125 + 0.0001], 0.0, 1, &[]);
        });
    });
    s.of(Red, NEAR * 0.55, |w| {
        w.twice(|w, s| w.slab(&circle((-0.0180, -0.0016), 0.0010, 10), [s * 0.01125 - 0.0001, s * 0.01125 + 0.0001], 0.0, 1, &[]));
    });
    s.of(Hold, FAR, |w| {
        w.slab(&bowed(&[(0.0060, -0.0225, 0.002), (-0.0340, -0.0225, 0.003), (-0.0480, -0.0300, 0.005), (-0.0445, -0.0400, 0.014), (-0.0520, -0.0680, 0.040), (-0.0670, -0.1060, 0.006), (-0.0620, -0.1150, 0.004), (-0.0260, -0.1150, 0.006), (-0.0190, -0.0920, 0.020), (-0.0090, -0.0660, 0.012), (-0.0105, -0.0500, 0.012), (0.0010, -0.0360, 0.010)]), [-0.0130, 0.0130], 0.0064, 5, &[]);
    });
    s.of(Shell, NEAR, |w| w.slab(&bowed(&[(-0.0660, -0.1120, 0.002), (-0.0235, -0.1120, 0.002), (-0.0250, -0.1172, 0.002), (-0.0620, -0.1172, 0.002)]), [-0.0122, 0.0122], 0.0016, 1, &[]));
    // The fore end stands free about the barrel: plates with slots, and one sees what is in it.
    s.of(Shell, FAR, |w| {
        let z = [0.1380, 0.3720];
        let side = |high: f32, off: f32| (0..5).map(|k| through(oblong((0.1665 + off + 0.0420 * k as f32, 0.0), (0.0160, high), high.min(0.0034)), 0.0007)).collect::<Vec<Cut>>();
        let c: [P; 8] = [(-0.0108, 0.0325), (-0.0225, 0.0220), (-0.0225, -0.0085), (-0.0115, -0.0205), (0.0115, -0.0205), (0.0225, -0.0085), (0.0225, 0.0220), (0.0108, 0.0325)];
        for k in 0..7 {
            let cuts = match k { 1 | 5 => side(0.0036, 0.0), 0 | 6 => side(0.0028, 0.0), 2 | 4 => side(0.0030, 0.0), _ => side(0.0036, 0.0) };
            panel(w, z, c[k], c[k + 1], 0.0026, &cuts);
        }
        w.rail(RAIL_TOP, [0.1400, 0.3720], 0.0106);
    });
    s.of(Steel, FAR, |w| {
        w.lathe((0.0, BORE), &[(0.1300, 0.0), (0.1300, 0.0145), (0.1500, 0.0145), (0.1510, 0.0094), (0.3180, 0.0094), (0.3200, 0.0086), (end - 0.0560, 0.0086), (end - 0.0550, 0.0080), (end - 0.0530, 0.0080), (end - 0.0530, 0.0)], 20);
        w.bar([0.0, 0.0245, 0.1380], [0.0, 0.0245, 0.3300], 0.0062, 14);
        w.slab(&bowed(&[(0.3280, -0.0060, 0.002), (0.3540, -0.0060, 0.002), (0.3540, 0.0210, 0.003), (0.3460, 0.0305, 0.003), (0.3280, 0.0305, 0.002)]), [-0.0115, 0.0115], 0.0020, 2, &[]);
        // The tube the gas leaves by looks out of the fore end.
        w.lathe((0.0, 0.0245), &[(0.3500, 0.0), (0.3500, 0.0070), (0.3780, 0.0070), (0.3788, 0.0062), (0.3788, 0.0)], 14);
    });
    s.when(Steel, FAR, When::Closed, Goes::Still, |w| w.bar([0.0, BORE, end - 0.0540], [0.0, BORE, end - 0.0300], 0.0086, 18));
    cage(s, [end - 0.0535, end], 0.0111, 5, 0.66, When::Open);
    // Its back: the plate with an eye for the sling, the nut in its notches, the tube of the spring with its ridge, the stock on it.
    s.of(Steel, MID, |w| {
        w.slab(&bowed(&[(-0.0745, 0.0190, 0.004), (-0.0705, 0.0190, 0.001), (-0.0705, -0.0170, 0.001), (-0.0745, -0.0170, 0.004)]), [-0.0162, 0.0162], 0.0020, 2, &[]);
        let gear: Vec<P> = (0..32).map(|k| { let a = k as f32 * std::f32::consts::TAU / 32.0; let r = if k % 4 == 0 { 0.0158 } else { 0.0174 }; (r * a.cos(), r * a.sin()) }).collect();
        w.drawn(&gear, &[[0.0, BORE, -0.0830], [0.0, BORE, -0.0745]], [0.0, 1.0, 0.0], &|_| 1.0, 0.0008);
        w.turned([-0.0150, -0.0080, -0.0735], [-0.0215, -0.0080, -0.0735], &[(0.0, 0.0), (0.0, 0.0062), (0.0055, 0.0062), (0.0062, 0.0054), (0.0062, 0.0036), (0.0010, 0.0036), (0.0010, 0.0)], 16);
    });
    s.of(Lower, FAR, |w| {
        w.lathe((0.0, BORE), &[(-0.2600, 0.0), (-0.2600, 0.0138), (-0.2590, 0.0146), (-0.1010, 0.0146), (-0.1000, 0.0140), (-0.0820, 0.0140), (-0.0820, 0.0)], 24);
        w.slab(&bowed(&[(-0.2590, -0.0040, 0.0), (-0.0960, -0.0040, 0.0), (-0.1000, -0.0145, 0.003), (-0.2590, -0.0145, 0.001)]), [-0.0055, 0.0055], 0.0010, 1, &[]);
    });
    s.when(Shell, FAR, When::Stock, Goes::Still, |w| {
        let hollow = |s: i8| pocket(s, oblong((-0.2080, 0.0050), (0.0540, 0.0058), 0.0045), 0.0016, 0.0010);
        w.slab(&bowed(&[(-0.2870, 0.0260, 0.003), (-0.1560, 0.0260, 0.008), (-0.1380, 0.0200, 0.006), (-0.1340, -0.0120, 0.006), (-0.1850, -0.0205, 0.030), (-0.2380, -0.0620, 0.050), (-0.2590, -0.0900, 0.010), (-0.2870, -0.0920, 0.003)]), [-0.0170, 0.0170], 0.0070, 5, &[
            through(bowed(&[(-0.2740, -0.0240, 0.004), (-0.2120, -0.0230, 0.004), (-0.2460, -0.0520, 0.010), (-0.2700, -0.0760, 0.005)]), 0.0016), hollow(-1), hollow(1),
        ]);
        w.slab(&bowed(&[(-0.1800, -0.0180, 0.002), (-0.1460, -0.0150, 0.002), (-0.1480, -0.0225, 0.002), (-0.1760, -0.0265, 0.002)]), [-0.0080, 0.0080], 0.0018, 2, &[]);
    });
    s.when(Pad, FAR, When::Stock, Goes::Still, |w| {
        let mut line = vec![(-0.2865, 0.0270), (-0.2865, -0.0930)];
        for k in 0..44 {
            line.push((if k % 4 < 2 { -0.2970 } else { -0.2956 }, -0.0930 + 0.120 * (k as f32 + 0.5) / 44.0));
        }
        w.slab(&line, [-0.0160, 0.0160], 0.0026, 3, &[]);
    });
    front_post(s, 0.3540, RAIL_TOP - 0.0020, 0.0640);
    rear_hole(s, -0.0420, RAIL_TOP - 0.0020, 0.0620);
}

fn pressed(s: &mut Shop) {
    use Dress::*;
    let end = MUZZLE[1];
    s.of(Blued, FAR, |w| {
        let dent = |s: i8| pocket(s, oblong((0.0980, -0.0085), (0.0190, 0.0052), 0.0045), 0.0013, 0.0012);
        w.slab(&bowed(&[(-0.0790, 0.0130, 0.0), (-0.0790, -0.0210, 0.004), (-0.0680, -0.0285, 0.003), (0.0620, -0.0285, 0.001), (0.1660, -0.0265, 0.001), (0.1680, 0.0130, 0.0)]), [-0.0152, 0.0152], 0.0013, 3, &[dent(1), dent(-1)]);
        // The folded edge on which the bolt slides, along its top.
        w.twice(|w, s| w.brick([s * 0.0148, 0.0118, 0.020], [0.0011, 0.0011, 0.0960], 0.0004));
    });
    s.of(Lower, FAR, |w| {
        // The lid with its pressed ribs.
        let mut at = vec![(-0.0810, 0.0150, 0.0120, 0.0080, 0.0120), (-0.0800, 0.0160, 0.0136, 0.0110, 0.0136), (-0.0740, 0.0180, 0.0146, 0.0146, 0.0146)];
        for k in 0..6 {
            let z = -0.0620 + 0.0305 * k as f32;
            at.extend([(z, 0.0185, 0.0146, 0.0152, 0.0146), (z + 0.0018, 0.0185, 0.0152, 0.0158, 0.0151), (z + 0.0056, 0.0185, 0.0152, 0.0158, 0.0151), (z + 0.0074, 0.0185, 0.0146, 0.0152, 0.0146)]);
        }
        at.extend([(0.1330, 0.0185, 0.0146, 0.0152, 0.0146), (0.1338, 0.0185, 0.0138, 0.0144, 0.0138)]);
        w.grows(0.0, &at);
    });
    s.of(Steel, MID, |w| {
        w.brick([0.0, 0.0225, -0.0818], [0.0046, 0.0052, 0.0030], 0.0010);
        rivets(w, 0.0152, &[(0.1540, 0.0045, 0.0026), (0.1540, -0.0185, 0.0026), (0.1420, -0.0185, 0.0024), (-0.0660, 0.0040, 0.0026), (-0.0600, -0.0190, 0.0024), (0.0480, -0.0200, 0.0024), (-0.0200, -0.0240, 0.0020)]);
        for p in [(0.0100, -0.0070), (0.0280, -0.0070)] {
            w.pin(0.0152, p, 0.0023);
        }
        // The long lever on its right, which shuts the slot when it is up, and its tab.
        w.slab(&bowed(&[(-0.0300, -0.0130, 0.004), (-0.0260, 0.0000, 0.005), (0.0500, 0.0060, 0.003), (0.0620, 0.0050, 0.002), (0.0610, -0.0015, 0.002), (0.0480, -0.0040, 0.003), (-0.0100, -0.0160, 0.006)]), [0.0158, 0.0170], 0.0004, 1, &[pocket(1, bowed(&[(-0.0100, -0.0070, 0.002), (0.0440, 0.0000, 0.002), (0.0440, 0.0026, 0.001), (-0.0120, -0.0035, 0.002)]), 0.0006, 0.0005)]);
        w.brick([0.0182, 0.0010, 0.0580], [0.0016, 0.0032, 0.0016], 0.0006);
        w.turned([0.0150, -0.0080, -0.0200], [0.0182, -0.0080, -0.0200], &[(0.0, 0.0), (0.0, 0.0050), (0.0024, 0.0050), (0.0032, 0.0040), (0.0032, 0.0)], 14);
    });
    s.of(White, NEAR * 0.55, |w| w.slab(&oblong((0.0660, -0.0080), (0.0008, 0.0022), 0.0003), [0.0152, 0.0154], 0.0, 1, &[]));
    s.when(Bright, MID, When::Always, Goes::Bolt, |w| {
        w.slab(&bowed(&[(0.0360, 0.0135, 0.001), (0.1240, 0.0135, 0.001), (0.1240, 0.0240, 0.002), (0.1100, 0.0268, 0.004), (0.0420, 0.0268, 0.003), (0.0360, 0.0220, 0.003)]), [0.0060, 0.0161], 0.0016, 2, &[pocket(1, oblong((0.0620, 0.0190), (0.0180, 0.0024), 0.001), 0.0008, 0.0004)]);
        // Its handle, a hook of round steel.
        w.turned([0.0140, 0.0200, 0.0960], [0.0375, 0.0192, 0.0975], &[(0.0, 0.0), (0.0, 0.0058), (0.0060, 0.0044), (0.0150, 0.0040), (0.0190, 0.0050), (0.0225, 0.0050), (0.0236, 0.0038), (0.0236, 0.0)], 16);
    });
    s.of(Hole, MID, |w| w.brick([0.0147, 0.0128, 0.0780], [0.0010, 0.0008, 0.0480], 0.0));
    // The block of the rear sight with its leaf, the pieces of steel that hold the wood, the barrel with what sits on it.
    s.of(Steel, FAR, |w| {
        w.slab(&bowed(&[(0.1340, 0.0040, 0.0), (0.1860, 0.0040, 0.0), (0.1850, 0.0260, 0.002), (0.1760, 0.0355, 0.004), (0.1560, 0.0385, 0.002), (0.1370, 0.0355, 0.003)]), [-0.0120, 0.0120], 0.0018, 2, &[]);
        w.grows(0.0, &[(0.1800, -0.0030, 0.0190, 0.0215, 0.009), (0.1860, -0.0030, 0.0190, 0.0215, 0.009)]);
        w.grows(0.0, &[(0.3370, -0.0010, 0.0196, 0.0215, 0.011), (0.3380, -0.0010, 0.0206, 0.0225, 0.011), (0.3490, -0.0010, 0.0196, 0.0215, 0.011), (0.3500, -0.0010, 0.0160, 0.0180, 0.010)]);
        w.lathe((0.0, BORE), &[(0.1700, 0.0), (0.1700, 0.0095), (0.3500, 0.0095), (0.3510, 0.0084), (end - 0.0420, 0.0084), (end - 0.0420, 0.0)], 18);
        // Where the gas is taken off the barrel, aslant.
        w.slab(&bowed(&[(0.3510, -0.0055, 0.003), (0.3880, -0.0055, 0.003), (0.3880, 0.0130, 0.003), (0.3700, 0.0350, 0.003), (0.3510, 0.0365, 0.002)]), [-0.0098, 0.0098], 0.0022, 2, &[]);
        w.lathe((0.0, 0.0255), &[(0.2980, 0.0), (0.2980, 0.0092), (0.3060, 0.0092), (0.3070, 0.0084), (0.3540, 0.0084), (0.3540, 0.0)], 18);
        // The foot of the front sight.
        w.lathe((0.0, BORE), &[(0.4760, 0.0), (0.4760, 0.0112), (0.4770, 0.0120), (0.5080, 0.0120), (0.5090, 0.0112), (0.5090, 0.0)], 18);
        w.slab(&bowed(&[(0.4800, 0.0100, 0.0), (0.5060, 0.0100, 0.0), (0.5010, 0.0360, 0.002), (0.4870, 0.0360, 0.002)]), [-0.0078, 0.0078], 0.0014, 1, &[through(oblong((0.4935, 0.0240), (0.0036, 0.0044), 0.003), 0.0005)]);
        w.slab(&bowed(&[(0.4860, -0.0060, 0.001), (0.5060, -0.0060, 0.001), (0.5040, -0.0145, 0.002), (0.4880, -0.0145, 0.002)]), [-0.0042, 0.0042], 0.0008, 1, &[]);
    });
    s.of(Steel, MID, |w| {
        // Ears that bend towards each other over the post.
        w.twice(|w, s| {
            let way = through_these(&[[s * 0.0070, 0.0330, 0.4940], [s * 0.0100, 0.0430, 0.4940], [s * 0.0098, 0.0530, 0.4940], [s * 0.0060, 0.0605, 0.4940]], 4);
            w.strip(&way, [0.0, 0.0, 1.0], (0.0011, 0.0052), 0.0007);
        });
        w.bar([0.0, 0.0340, 0.4940], [0.0, 0.0400, 0.4940], 0.0026, 10);
        w.bar([0.0, 0.0400, 0.4940], [0.0, 0.0560, 0.4940], 0.0011, 8);
        w.bar([0.0, -0.0115, 0.3400], [0.0, -0.0115, 0.5120], 0.0025, 10);
        // Holes in the tube of the gas, as dark as they are.
        w.set([0.0, 0.0, 0.1530], [[1.0, 0.0, 0.0], [0.0, 0.9998, 0.018], [0.0, -0.018, 0.9998]], |w| {
            w.brick([0.0, 0.0392, 0.0], [0.0062, 0.0015, 0.0285], 0.0005);
            w.brick([0.0, 0.0394, 0.0100], [0.0092, 0.0030, 0.0050], 0.0010);
            for k in 0..7 {
                w.brick([0.0, 0.0408, -0.0060 - 0.0026 * k as f32], [0.0060, 0.0003, 0.0004], 0.0001);
            }
        });
        w.twice(|w, s| w.slab(&bowed(&[(0.1225, 0.0400, 0.0), (0.1262, 0.0400, 0.0), (0.1262, 0.0476, 0.0008), (0.1225, 0.0476, 0.0008)]), [s * 0.0038 - 0.0026, s * 0.0038 + 0.0026], 0.0004, 1, &[]));
        // The eye of the sling before, and a small lever that holds the wood.
        bent(w, -0.0150, &[(0.3620, -0.0050), (0.3600, -0.0150), (0.3700, -0.0190), (0.3800, -0.0150), (0.3780, -0.0050)], (0.0012, 0.0012), 4);
        w.slab(&oblong((0.3430, 0.0060), (0.0040, 0.0080), 0.002), [0.0200, 0.0225], 0.0008, 1, &[]);
    });
    s.of(Hole, NEAR, |w| {
        for k in 0..4 {
            w.twice(|w, s| w.bar([s * 0.0058, 0.0300, 0.3130 + 0.0090 * k as f32], [s * 0.0066, 0.0308, 0.3130 + 0.0090 * k as f32], 0.0018, 8));
        }
    });
    s.of(Wood, FAR, |w| {
        w.grows(0.0, &[(0.1850, -0.0100, 0.0186, 0.0160, 0.010), (0.1870, -0.0100, 0.0200, 0.0174, 0.011), (0.2050, -0.0110, 0.0216, 0.0190, 0.012), (0.2300, -0.0122, 0.0232, 0.0204, 0.013), (0.2700, -0.0126, 0.0236, 0.0208, 0.013), (0.2950, -0.0118, 0.0226, 0.0196, 0.012), (0.3120, -0.0095, 0.0208, 0.0172, 0.011), (0.3370, -0.0085, 0.0200, 0.0162, 0.011)]);
        w.grows(0.0, &[(0.1870, 0.0240, 0.0128, 0.0108, 0.0105), (0.1890, 0.0242, 0.0142, 0.0122, 0.0118), (0.2400, 0.0246, 0.0148, 0.0128, 0.0124), (0.2940, 0.0242, 0.0142, 0.0122, 0.0118), (0.2980, 0.0240, 0.0124, 0.0104, 0.0100)]);
    });
    s.when(Wood, FAR, When::Stock, Goes::Still, |w| {
        w.grows(0.0, &[(-0.0780, -0.0080, 0.0136, 0.0160, 0.008), (-0.0840, -0.0090, 0.0156, 0.0180, 0.010), (-0.1100, -0.0125, 0.0172, 0.0212, 0.013), (-0.1600, -0.0210, 0.0180, 0.0280, 0.014), (-0.2200, -0.0310, 0.0184, 0.0358, 0.014), (-0.2800, -0.0405, 0.0184, 0.0435, 0.012)]);
    });
    s.when(Steel, FAR, When::Stock, Goes::Still, |w| {
        w.grows(0.0, &[(-0.2795, -0.0405, 0.0182, 0.0432, 0.012), (-0.2830, -0.0405, 0.0182, 0.0432, 0.012), (-0.2845, -0.0405, 0.0168, 0.0418, 0.011)]);
        w.brick([0.0, -0.0300, -0.2848], [0.0080, 0.0160, 0.0008], 0.0004);
        w.screw(-1.0, 0.0165, (-0.2450, -0.0480), 0.0032);
        bent(w, -0.0195, &[(-0.2560, -0.0420), (-0.2570, -0.0520), (-0.2450, -0.0560), (-0.2330, -0.0520), (-0.2340, -0.0420)], (0.0013, 0.0013), 4);
    });
    s.of(Steel, FAR, |w| {
        w.brick([0.0, 0.0060, -0.0850], [0.0060, 0.0050, 0.0090], 0.0015);
        // What a whole stock leaves before his own eyes: the iron tang it is screwed to.
    });
    s.of(Hold, FAR, |w| {
        w.slab(&bowed(&[(0.0040, -0.0265, 0.001), (-0.0420, -0.0265, 0.003), (-0.0500, -0.0480, 0.030), (-0.0700, -0.1030, 0.006), (-0.0640, -0.1125, 0.004), (-0.0300, -0.1110, 0.006), (-0.0170, -0.0740, 0.030), (-0.0060, -0.0460, 0.012)]), [-0.0128, 0.0128], 0.0062, 5, &[]);
    });
    s.of(Blued, MID, |w| {
        bent(w, 0.0, &[(0.0520, -0.0285), (0.0510, -0.0450), (0.0460, -0.0590), (0.0300, -0.0610), (0.0060, -0.0605), (-0.0080, -0.0560), (-0.0140, -0.0285)], (0.0009, 0.0068), 5);
        bent(w, 0.0, &[(0.0600, -0.0285), (0.0590, -0.0420), (0.0540, -0.0540)], (0.0016, 0.0052), 4);
    });
    s.of(Bright, MID, |w| bent(w, 0.0, &[(0.0170, -0.0270), (0.0190, -0.0370), (0.0240, -0.0460), (0.0320, -0.0530)], (0.0021, 0.0035), 4));
    // The rail on its left side for a sight, and what is clamped there when one is on it.
    s.of(Steel, FAR, |w| {
        w.slab(&bowed(&[(-0.0360, -0.0040, 0.001), (0.0620, -0.0040, 0.001), (0.0620, -0.0170, 0.001), (-0.0360, -0.0170, 0.001)]), [-0.0188, -0.0145], 0.0012, 1, &[pocket(-1, oblong((0.0130, -0.0105), (0.0200, 0.0022), 0.002), 0.0015, 0.0004)]);
        for z in [-0.0280, 0.0420, 0.0540] {
            w.screw(-1.0, 0.0180, (z, -0.0105), 0.0030);
        }
    });
    s.when(Black, FAR, When::Sighted, Goes::Still, |w| {
        let hole = |z: f32, y: f32, a: f32, b: f32| through(oblong((z, y), (a, b), 0.004), 0.0008);
        w.slab(&bowed(&[(-0.0300, -0.0200, 0.003), (0.0560, -0.0200, 0.003), (0.0560, 0.0060, 0.006), (0.0440, 0.0380, 0.004), (-0.0200, 0.0380, 0.004), (-0.0300, 0.0060, 0.006)]), [-0.0262, -0.0192], 0.0016, 2, &[hole(-0.0080, 0.0160, 0.0090, 0.0085), hole(0.0300, 0.0160, 0.0100, 0.0085)]);
        w.brick([-0.0080, 0.0356, 0.0120], [0.0180, 0.0024, 0.0320], 0.0010);
        w.rail(RAIL_TOP, [-0.0480, 0.0960], 0.0106);
        w.turned([-0.0262, -0.0110, 0.0130], [-0.0345, -0.0110, 0.0130], &[(0.0, 0.0), (0.0, 0.0078), (0.0020, 0.0084), (0.0060, 0.0084), (0.0075, 0.0070), (0.0075, 0.0)], 18);
        w.slab(&bowed(&[(0.0100, -0.0160, 0.003), (0.0160, -0.0160, 0.003), (0.0440, -0.0120, 0.003), (0.0440, -0.0080, 0.003), (0.0160, -0.0060, 0.003), (0.0100, -0.0060, 0.003)]), [-0.0335, -0.0300], 0.0008, 1, &[]);
    });
    // The end of the barrel, cut aslant: its lower lip stands out.
    s.when(Steel, FAR, When::Open, Goes::Still, |w| {
        w.lathe((0.0, BORE), &[(end - 0.0460, 0.0), (end - 0.0460, 0.0102), (end - 0.0450, 0.0108), (end - 0.0300, 0.0108), (end - 0.0290, 0.0100), (end - 0.0290, 0.0)], 18);
        let ring = |r: f32, z: &dyn Fn(f32) -> f32| (0..20).map(|k| { let (s, c) = (k as f32 * std::f32::consts::TAU / 20.0).sin_cos(); [r * s, BORE + r * c, z(r * c)] }).collect::<Vec<V>>();
        let lip = |y: f32| end - 0.0100 - 0.80 * y;
        w.over(&[ring(0.0104, &|_| end - 0.0300), ring(0.0104, &lip), ring(0.0078, &lip), ring(0.0078, &|_| end - 0.0270)]);
    });
    s.when(Hole, MID, When::Open, Goes::Still, |w| w.bar([0.0, BORE, end - 0.0272], [0.0, BORE, end - 0.0266], 0.0042, 10));
}

fn short(s: &mut Shop) {
    use Dress::*;
    let end = MUZZLE[2];
    s.of(Shell, FAR, |w| {
        let mut cuts = vec![pocket(1, oblong((0.0740, 0.0150), (0.0270, 0.0080), 0.002), 0.0080, 0.0006), pocket(-1, oblong((0.1330, 0.0215), (0.0520, 0.0032), 0.0028), 0.0060, 0.0006)];
        // Shallow fields that make a thin wall stiff.
        cuts.extend([pocket(-1, bowed(&[(-0.0700, 0.0240, 0.003), (0.0560, 0.0240, 0.003), (0.0560, 0.0060, 0.003), (-0.0700, 0.0060, 0.003)]), 0.0010, 0.0008), pocket(1, bowed(&[(-0.0700, 0.0240, 0.003), (0.0260, 0.0240, 0.003), (0.0260, 0.0060, 0.003), (-0.0700, 0.0060, 0.003)]), 0.0010, 0.0008)]);
        w.slab(&bowed(&[(-0.0860, -0.0060, 0.0), (0.1920, -0.0060, 0.0), (0.1920, 0.0345, 0.004), (-0.0720, 0.0345, 0.008), (-0.0860, 0.0270, 0.006)]), [-0.0185, 0.0185], 0.0058, 5, &cuts);
        w.slab(&bowed(&[(-0.0800, 0.0000, 0.0), (0.1000, 0.0000, 0.0), (0.1000, -0.0330, 0.003), (-0.0380, -0.0330, 0.006), (-0.0620, -0.0240, 0.010), (-0.0800, -0.0120, 0.006)]), [-0.0166, 0.0166], 0.0042, 4, &[]);
        let rib = |s: i8, k: f32| pocket(s, oblong((0.1115 + 0.0125 * k, -0.0330), (0.0036, 0.0240), 0.002), 0.0010, 0.0007);
        w.slab(&bowed(&[(0.0950, -0.0020, 0.0), (0.1520, -0.0020, 0.0), (0.1500, -0.0640, 0.003), (0.1000, -0.0660, 0.003)]), [-0.0180, 0.0180], 0.0036, 4, &[rib(-1, 0.0), rib(-1, 1.0), rib(-1, 2.0), rib(1, 0.0), rib(1, 1.0), rib(1, 2.0)]);
        // The fore end, with upright grooves for the hand.
        let grooves: Vec<Cut> = [-1i8, 1].into_iter().flat_map(|s| (0..6).map(move |k| pocket(s, oblong((0.1720 + 0.0155 * k as f32, -0.0060), (0.0042, 0.0135), 0.0035), 0.0016, 0.0012))).collect();
        w.slab(&bowed(&[(0.1500, 0.0320, 0.004), (0.2620, 0.0320, 0.008), (0.2740, 0.0200, 0.010), (0.2680, -0.0120, 0.014), (0.2480, -0.0270, 0.012), (0.1500, -0.0300, 0.003)]), [-0.0208, 0.0208], 0.0076, 5, &grooves);
        // The guard before the trigger is of one piece with it.
        bent(w, 0.0, &[(0.0960, -0.0300), (0.0850, -0.0520), (0.0640, -0.0620), (0.0300, -0.0610), (0.0080, -0.0540), (-0.0060, -0.0330)], (0.0026, 0.0068), 6);
    });
    s.of(Hold, FAR, |w| {
        w.slab(&bowed(&[(0.0080, -0.0280, 0.002), (-0.0380, -0.0270, 0.004), (-0.0500, -0.0360, 0.008), (-0.0480, -0.0500, 0.014), (-0.0560, -0.0760, 0.040), (-0.0690, -0.1080, 0.007), (-0.0630, -0.1170, 0.005), (-0.0250, -0.1150, 0.007), (-0.0160, -0.0850, 0.030), (-0.0060, -0.0560, 0.014), (0.0020, -0.0420, 0.010)]), [-0.0140, 0.0140], 0.0070, 5, &[]);
    });
    s.when(Bright, MID, When::Always, Goes::Bolt, |w| {
        w.slab(&bowed(&[(0.0480, 0.0060, 0.001), (0.1000, 0.0060, 0.001), (0.1000, 0.0240, 0.001), (0.0480, 0.0240, 0.001)]), [0.0040, 0.0140], 0.0014, 1, &[pocket(1, bowed(&[(0.0760, 0.0110, 0.001), (0.0970, 0.0110, 0.001), (0.0970, 0.0190, 0.001), (0.0780, 0.0190, 0.001)]), 0.0016, 0.0004)]);
    });
    s.of(Steel, MID, |w| {
        // The handle that lies folded in its slot before, screws, the trigger.
        w.turned([-0.0130, 0.0215, 0.1760], [-0.0360, 0.0225, 0.1740], &[(0.0, 0.0), (0.0, 0.0030), (0.0060, 0.0036), (0.0080, 0.0054), (0.0180, 0.0060), (0.0220, 0.0052), (0.0230, 0.0034), (0.0230, 0.0)], 16);
        w.brick([-0.0150, 0.0215, 0.1760], [0.0030, 0.0026, 0.0100], 0.0008);
        bent(w, 0.0, &[(0.0240, -0.0300), (0.0255, -0.0390), (0.0300, -0.0470), (0.0380, -0.0540)], (0.0024, 0.0034), 4);
        for p in [(-0.0600, -0.0110), (0.0880, -0.0150), (0.1440, -0.0120)] {
            w.pin(if p.0 > 0.1 { 0.0180 } else { 0.0166 }, p, 0.0034);
        }
        for z in [0.1600, 0.2560] {
            w.twice(|w, s| w.screw(s, 0.0206, (z, 0.0180), 0.0028));
        }
    });
    s.of(Lower, MID, |w| {
        // Levers on both sides, the release behind the magazine, the catch of the bolt.
        w.twice(|w, s| w.set([0.0; 3], mirrored(s), |w| {
            w.turned([0.0155, -0.0120, -0.0140], [0.0195, -0.0120, -0.0140], &[(0.0, 0.0), (0.0, 0.0072), (0.0032, 0.0072), (0.0040, 0.0062), (0.0040, 0.0)], 18);
            w.slab(&bowed(&[(-0.0190, -0.0150, 0.002), (-0.0180, -0.0080, 0.003), (0.0060, -0.0060, 0.003), (0.0110, -0.0090, 0.002), (0.0080, -0.0135, 0.002)]), [0.0180, 0.0214], 0.0012, 2, &[]);
        }));
        bent(w, 0.0, &[(0.0900, -0.0330), (0.0880, -0.0450), (0.0910, -0.0560)], (0.0030, 0.0095), 4);
        w.slab(&bowed(&[(0.0700, -0.0010, 0.002), (0.0880, 0.0010, 0.002), (0.0880, -0.0060, 0.002), (0.0720, -0.0080, 0.002)]), [-0.0205, -0.0160], 0.0012, 2, &[]);
    });
    s.of(White, NEAR * 0.55, |w| {
        w.twice(|w, s| {
            for (z, y, a, b) in [(0.0160, -0.0190, 0.0022, 0.0008), (0.0010, 0.0010, 0.0008, 0.0008), (0.0050, 0.0010, 0.0008, 0.0008)] {
                w.slab(&oblong((z, y), (a, b), 0.0004), [s * 0.01665 - 0.0001, s * 0.01665 + 0.0001], 0.0, 1, &[]);
            }
        });
    });
    s.when(Steel, FAR, When::Sighted, Goes::Still, |w| {
        w.rail(RAIL_TOP, [-0.0620, 0.1300], 0.0106);
        for z in [-0.0450, 0.1130] {
            w.twice(|w, s| w.screw(s, 0.0078, (z, 0.0350), 0.0024));
        }
    });
    s.when(Shell, FAR, When::Bare, Goes::Still, |w| {
        w.slab(&bowed(&[(-0.0580, 0.0330, 0.0), (-0.0180, 0.0330, 0.0), (-0.0260, 0.0420, 0.006), (-0.0560, 0.0420, 0.004)]), [-0.0100, 0.0100], 0.0024, 2, &[]);
        w.slab(&bowed(&[(0.2200, 0.0300, 0.0), (0.2640, 0.0300, 0.0), (0.2520, 0.0420, 0.004), (0.2360, 0.0420, 0.006)]), [-0.0090, 0.0090], 0.0024, 2, &[]);
    });
    front_post(s, 0.2440, 0.0400, 0.0600);
    rear_hole(s, -0.0420, 0.0400, 0.0590);
    s.of(Steel, FAR, |w| {
        w.lathe((0.0, BORE), &[(0.2500, 0.0), (0.2500, 0.0140), (0.2780, 0.0140), (0.2800, 0.0120), (0.2860, 0.0120), (0.2870, 0.0092), (end - 0.0340, 0.0092), (end - 0.0340, 0.0)], 20);
    });
    s.when(Steel, FAR, When::Open, Goes::Still, |w| {
        // Three lugs for what is locked on there, a thread, and a ring that guards it.
        for k in 0..3 {
            let (sin, cos) = (k as f32 * 2.094 + 0.5).sin_cos();
            w.set([0.0, BORE, end - 0.0390], [[sin, cos, 0.0], [cos, -sin, 0.0], [0.0, 0.0, 1.0]], |w| w.brick([0.0098, 0.0, 0.0], [0.0032, 0.0036, 0.0055], 0.0008));
        }
        let mut line = vec![(end - 0.0340, 0.0), (end - 0.0340, 0.0078)];
        for k in 0..9 {
            line.extend([(end - 0.0330 + 0.0016 * k as f32, 0.0085), (end - 0.0322 + 0.0016 * k as f32, 0.0078)]);
        }
        line.extend([(end - 0.0178, 0.0078), (end - 0.0178, 0.0)]);
        w.lathe((0.0, BORE), &line, 18);
        w.lathe((0.0, BORE), &[(end - 0.0180, 0.0), (end - 0.0180, 0.0100), (end - 0.0168, 0.0108), (end - 0.0016, 0.0108), (end, 0.0096), (end, 0.0070), (end - 0.0020, 0.0060), (end - 0.0100, 0.0060), (end - 0.0100, 0.0)], 20);
        for k in 0..12 {
            let (sin, cos) = (k as f32 * 0.5236).sin_cos();
            w.brick([0.0107 * sin, BORE + 0.0107 * cos, end - 0.0092], [0.0007, 0.0007, 0.0060], 0.0002);
        }
    });
    s.when(Steel, FAR, When::Closed, Goes::Still, |w| w.bar([0.0, BORE, end - 0.0350], [0.0, BORE, end - 0.0200], 0.0092, 18));
    s.when(Hole, MID, When::Open, Goes::Still, |w| w.bar([0.0, BORE, end - 0.0101], [0.0, BORE, end - 0.0096], 0.0057, 12));
    // The stock folds about a hinge: a frame with an open middle and its rubber.
    s.of(Shell, FAR, |w| {
        w.slab(&bowed(&[(-0.1000, 0.0290, 0.004), (-0.0840, 0.0290, 0.001), (-0.0840, -0.0140, 0.001), (-0.1000, -0.0100, 0.004)]), [-0.0140, 0.0140], 0.0030, 3, &[]);
    });
    s.of(Steel, MID, |w| {
        w.bar([0.0130, 0.0310, -0.0930], [0.0130, -0.0140, -0.0930], 0.0042, 12);
        w.slab(&oblong((-0.0920, 0.0080), (0.0040, 0.0070), 0.002), [-0.0165, -0.0130], 0.0010, 1, &[]);
    });
    s.when(Shell, FAR, When::Stock, Goes::Still, |w| {
        w.slab(&bowed(&[(-0.0980, 0.0270, 0.003), (-0.2780, 0.0300, 0.004), (-0.2780, -0.0680, 0.005), (-0.2600, -0.0680, 0.008), (-0.1980, -0.0150, 0.030), (-0.0980, -0.0080, 0.003)]), [-0.0098, 0.0098], 0.0036, 4, &[through(bowed(&[(-0.1160, 0.0150, 0.003), (-0.2620, 0.0170, 0.004), (-0.2620, -0.0460, 0.008), (-0.1960, 0.0010, 0.030), (-0.1160, 0.0040, 0.003)]), 0.0022)]);
    });
    s.when(Pad, FAR, When::Stock, Goes::Still, |w| {
        w.slab(&bowed(&[(-0.2775, 0.0320, 0.003), (-0.2890, 0.0300, 0.005), (-0.2860, -0.0180, 0.100), (-0.2890, -0.0680, 0.005), (-0.2775, -0.0700, 0.003)]), [-0.0140, 0.0140], 0.0034, 3, &[]);
    });
}

fn long(s: &mut Shop) {
    use Dress::*;
    let end = MUZZLE[3];
    s.of(Upper, FAR, |w| {
        w.slab(&bowed(&[(-0.0850, -0.0040, 0.0), (0.1720, -0.0040, 0.0), (0.1720, 0.0325, 0.002), (-0.0620, 0.0325, 0.004), (-0.0790, 0.0260, 0.008), (-0.0850, 0.0100, 0.004)]), [-0.0150, 0.0150], 0.0030, 4, &[
            pocket(1, bowed(&[(0.0240, 0.0060, 0.002), (0.0980, 0.0060, 0.002), (0.0980, 0.0225, 0.002), (0.0300, 0.0225, 0.004)]), 0.0080, 0.0006),
            pocket(-1, oblong((0.1180, 0.0205), (0.0500, 0.0022), 0.002), 0.0040, 0.0004),
            pocket(-1, bowed(&[(-0.0500, 0.0050, 0.002), (0.0580, 0.0050, 0.002), (0.0580, 0.0260, 0.003), (-0.0440, 0.0260, 0.003)]), 0.0012, 0.0011),
        ]);
    });
    s.of(Lower, FAR, |w| {
        w.slab(&bowed(&[(-0.0850, -0.0020, 0.0), (-0.0850, -0.0140, 0.004), (-0.0680, -0.0230, 0.006), (-0.0400, -0.0300, 0.004), (0.0500, -0.0310, 0.002), (0.0505, -0.0460, 0.002), (0.1380, -0.0450, 0.002), (0.1400, -0.0330, 0.002), (0.1540, -0.0280, 0.006), (0.1560, -0.0020, 0.0)]), [-0.0143, 0.0143], 0.0020, 3, &[
            pocket(-1, bowed(&[(0.0600, -0.0120, 0.003), (0.1290, -0.0120, 0.003), (0.1290, -0.0380, 0.003), (0.0600, -0.0380, 0.003)]), 0.0009, 0.0007),
            pocket(1, bowed(&[(0.0600, -0.0120, 0.003), (0.1290, -0.0120, 0.003), (0.1290, -0.0380, 0.003), (0.0600, -0.0380, 0.003)]), 0.0009, 0.0007),
        ]);
        bent(w, 0.0, &[(0.0500, -0.0310), (0.0500, -0.0480), (0.0430, -0.0590), (0.0260, -0.0620), (0.0060, -0.0600), (-0.0040, -0.0500), (-0.0080, -0.0300)], (0.0015, 0.0055), 5);
    });
    // Over the bolt a lid of pressed steel, or a mount with a rail in its place.
    s.when(Blued, FAR, When::Bare, Goes::Still, |w| {
        let mut at = vec![(-0.0620, 0.0320, 0.0110, 0.0040, 0.004), (-0.0560, 0.0325, 0.0128, 0.0056, 0.005)];
        for k in 0..3 {
            let z = -0.0300 + 0.0600 * k as f32;
            at.extend([(z, 0.0325, 0.0128, 0.0056, 0.005), (z + 0.0020, 0.0325, 0.0134, 0.0064, 0.005), (z + 0.0340, 0.0325, 0.0134, 0.0064, 0.005), (z + 0.0360, 0.0325, 0.0128, 0.0056, 0.005)]);
        }
        at.push((0.1700, 0.0325, 0.0128, 0.0056, 0.005));
        w.grows(0.0, &at);
    });
    s.when(Black, FAR, When::Sighted, Goes::Still, |w| {
        w.slab(&bowed(&[(-0.0640, 0.0240, 0.003), (0.1680, 0.0240, 0.003), (0.1660, 0.0355, 0.002), (-0.0620, 0.0355, 0.002)]), [-0.0166, 0.0166], 0.0034, 3, &[]);
        w.rail(RAIL_TOP, [-0.0630, 0.1670], 0.0106);
        for z in [-0.0500, 0.0000, 0.1100, 0.1550] {
            w.twice(|w, s| w.screw(s, 0.0164, (z, 0.0285), 0.0026));
        }
    });
    s.when(Bright, MID, When::Always, Goes::Bolt, |w| {
        w.slab(&bowed(&[(0.0200, 0.0040, 0.001), (0.1000, 0.0040, 0.001), (0.1000, 0.0250, 0.001), (0.0200, 0.0250, 0.001)]), [0.0040, 0.0118], 0.0014, 1, &[pocket(1, bowed(&[(0.0700, 0.0090, 0.001), (0.0970, 0.0090, 0.001), (0.0970, 0.0190, 0.001), (0.0740, 0.0190, 0.001)]), 0.0018, 0.0004)]);
    });
    s.of(Steel, MID, |w| {
        w.screw(-1.0, 0.0143, (0.1480, -0.0140), 0.0062);
        w.screw(1.0, 0.0143, (0.1480, -0.0140), 0.0062);
        for p in [(0.0080, -0.0120), (0.0300, -0.0110), (0.0440, -0.0230)] {
            w.pin(0.0143, p, 0.0024);
        }
        bent(w, 0.0, &[(0.0200, -0.0290), (0.0220, -0.0390), (0.0270, -0.0480), (0.0350, -0.0550)], (0.0024, 0.0034), 4);
        // The lever that opens it at the back, the one for the thumb, the releases before the guard.
        w.slab(&oblong((0.1540, 0.0205), (0.0120, 0.0034), 0.002), [-0.0168, -0.0120], 0.0010, 1, &[]);
        w.slab(&bowed(&[(-0.0760, -0.0110, 0.003), (-0.0700, -0.0040, 0.003), (-0.0480, -0.0070, 0.002), (-0.0490, -0.0120, 0.002), (-0.0640, -0.0140, 0.003)]), [-0.0172, -0.0140], 0.0010, 2, &[]);
        w.turned([-0.0140, -0.0130, -0.0120], [-0.0178, -0.0130, -0.0120], &[(0.0, 0.0), (0.0, 0.0060), (0.0030, 0.0060), (0.0038, 0.0050), (0.0038, 0.0)], 16);
        w.slab(&bowed(&[(-0.0150, -0.0180, 0.003), (-0.0160, -0.0090, 0.003), (0.0060, -0.0040, 0.003), (0.0100, -0.0070, 0.002), (-0.0060, -0.0160, 0.004)]), [-0.0196, -0.0166], 0.0010, 2, &[]);
        bent(w, 0.0, &[(0.0520, -0.0440), (0.0480, -0.0520), (0.0490, -0.0600)], (0.0022, 0.0062), 4);
        w.slab(&bowed(&[(0.0480, -0.0190, 0.002), (0.0560, -0.0190, 0.002), (0.0560, -0.0330, 0.002), (0.0500, -0.0330, 0.002)]), [-0.0172, -0.0140], 0.0010, 2, &[]);
        // The bow to carry it by, folded down on its right.
        w.strip(&through_these(&[[0.0150, 0.0290, 0.1480], [0.0205, 0.0220, 0.1460], [0.0222, 0.0100, 0.1380], [0.0222, 0.0080, 0.1240]], 4), [0.0, 0.0, 1.0], (0.0018, 0.0026), 0.0015);
    });
    s.of(White, NEAR * 0.55, |w| {
        w.slab(&oblong((0.0060, -0.0200), (0.0008, 0.0020), 0.0003), [-0.01445, -0.0142], 0.0, 1, &[]);
        w.slab(&oblong((0.0150, -0.0040), (0.0008, 0.0020), 0.0003), [-0.01445, -0.0142], 0.0, 1, &[]);
    });
    // The knob of the handle on its left.
    s.when(Steel, MID, When::Always, Goes::Handle, |w| {
        w.turned([-0.0130, 0.0205, 0.1540], [-0.0360, 0.0205, 0.1520], &[(0.0, 0.0), (0.0, 0.0034), (0.0060, 0.0034), (0.0080, 0.0062), (0.0200, 0.0068), (0.0220, 0.0058), (0.0230, 0.0040), (0.0230, 0.0)], 18);
    });
    s.of(Wood, FAR, |w| {
        let vents = |s: i8| (0..5).map(move |k| pocket(s, oblong((0.2360 + 0.0400 * k as f32, 0.0100), (0.0135, 0.0034), 0.0033), 0.0070, 0.0010));
        let cuts: Vec<Cut> = vents(-1).chain(vents(1)).collect();
        w.slab(&bowed(&[(0.1740, 0.0240, 0.004), (0.4300, 0.0230, 0.006), (0.4340, 0.0180, 0.004), (0.4340, -0.0190, 0.006), (0.4260, -0.0240, 0.006), (0.3000, -0.0285, 0.100), (0.1740, -0.0270, 0.004)]), [-0.0214, 0.0214], 0.0095, 6, &cuts);
    });
    s.of(Wood, MID, |w| w.turned([0.0222, 0.0080, 0.1260], [0.0222, 0.0060, 0.0400], &[(0.0, 0.0), (0.0, 0.0046), (0.0040, 0.0062), (0.0430, 0.0070), (0.0820, 0.0062), (0.0860, 0.0046), (0.0860, 0.0)], 14));
    s.of(Steel, FAR, |w| {
        w.grows(0.0, &[(0.1500, 0.0000, 0.0140, 0.0220, 0.005), (0.1650, 0.0000, 0.0140, 0.0220, 0.005), (0.1660, 0.0000, 0.0185, 0.0250, 0.007), (0.1750, 0.0000, 0.0185, 0.0250, 0.007)]);
        w.grows(0.0, &[(0.4330, 0.0000, 0.0188, 0.0212, 0.009), (0.4390, 0.0000, 0.0188, 0.0212, 0.009), (0.4400, 0.0000, 0.0176, 0.0200, 0.009)]);
        w.lathe((0.0, BORE), &[(0.4300, 0.0), (0.4300, 0.0100), (0.5300, 0.0100), (0.5320, 0.0090), (end - 0.0800, 0.0090), (end - 0.0800, 0.0)], 20);
        // The tube of the gas with its ring to set it, the block under the front sight, the plug.
        w.lathe((0.0, 0.0240), &[(0.4380, 0.0), (0.4380, 0.0080), (0.4680, 0.0080), (0.4690, 0.0094), (0.4710, 0.0094), (0.4720, 0.0086), (0.4740, 0.0094), (0.4760, 0.0094), (0.4770, 0.0080), (0.5400, 0.0080), (0.5410, 0.0066), (0.5460, 0.0066), (0.5460, 0.0)], 18);
        w.slab(&bowed(&[(0.4960, -0.0060, 0.003), (0.5300, -0.0060, 0.003), (0.5310, 0.0240, 0.003), (0.5230, 0.0400, 0.003), (0.5050, 0.0400, 0.003), (0.4960, 0.0260, 0.004)]), [-0.0105, 0.0105], 0.0022, 2, &[]);
    });
    s.of(Steel, MID, |w| {
        w.bar([0.0, 0.0380, 0.5140], [0.0, 0.0610, 0.5140], 0.0012, 8);
        w.lathe((0.0, 0.0), &[(0.0, 0.0), (0.0, 0.0), (0.0, 0.0)], 3);
        w.twice(|w, s| w.slab(&bowed(&[(0.5060, 0.0360, 0.0), (0.5230, 0.0360, 0.0), (0.5190, 0.0640, 0.003), (0.5100, 0.0640, 0.003)]), [s * 0.0086 - 0.0012, s * 0.0086 + 0.0012], 0.0005, 1, &[]));
        bent(w, -0.0140, &[(0.4990, -0.0020), (0.4980, -0.0120), (0.5080, -0.0160), (0.5180, -0.0120), (0.5170, -0.0020)], (0.0013, 0.0013), 4);
    });
    s.when(Steel, FAR, When::Closed, Goes::Still, |w| w.bar([0.0, BORE, end - 0.0810], [0.0, BORE, end - 0.0300], 0.0090, 18));
    cage(s, [end - 0.0800, end], 0.0112, 4, 0.60, When::Open);
    s.when(Wood, FAR, When::Stock, Goes::Still, |w| {
        w.grows(0.0, &[(-0.0830, -0.0050, 0.0142, 0.0150, 0.009), (-0.0880, -0.0060, 0.0160, 0.0172, 0.011), (-0.1200, -0.0110, 0.0172, 0.0230, 0.014), (-0.1700, -0.0190, 0.0182, 0.0330, 0.015), (-0.2200, -0.0265, 0.0186, 0.0420, 0.015), (-0.2760, -0.0335, 0.0186, 0.0495, 0.013)]);
    });
    s.when(Pad, FAR, When::Stock, Goes::Still, |w| {
        w.grows(0.0, &[(-0.2755, -0.0335, 0.0182, 0.0490, 0.013), (-0.2800, -0.0335, 0.0182, 0.0490, 0.013), (-0.2806, -0.0335, 0.0172, 0.0480, 0.012), (-0.2822, -0.0335, 0.0172, 0.0480, 0.012), (-0.2828, -0.0335, 0.0182, 0.0490, 0.013), (-0.2880, -0.0335, 0.0178, 0.0486, 0.013), (-0.2905, -0.0335, 0.0150, 0.0450, 0.012)]);
    });
    s.when(Steel, MID, When::Stock, Goes::Still, |w| {
        bent(w, 0.0, &[(-0.2520, -0.0700), (-0.2530, -0.0800), (-0.2400, -0.0840), (-0.2270, -0.0770), (-0.2280, -0.0660)], (0.0014, 0.0014), 4);
    });
    s.of(Hold, FAR, |w| {
        w.slab(&bowed(&[(0.0040, -0.0290, 0.001), (-0.0400, -0.0270, 0.003), (-0.0500, -0.0480, 0.030), (-0.0690, -0.1040, 0.006), (-0.0640, -0.1140, 0.004), (-0.0270, -0.1140, 0.006), (-0.0160, -0.0780, 0.030), (-0.0060, -0.0500, 0.012)]), [-0.0132, 0.0132], 0.0064, 5, &[]);
    });
    // Its rear sight: a slide with a hole on the slope behind the lid.
    rear_hole(s, -0.0520, 0.0370, 0.0580);
}

/// Where the magazine of each gun goes: its middle above and below, as (z, y), how much it bends, and half how thick and how deep it is.
pub struct Mag {
    pub from: P,
    pub to: P,
    pub bends: f32,
    pub half: P,
}

pub const MAGS: [Mag; 4] = [
    Mag { from: (0.096, -0.026), to: (0.112, -0.180), bends: 0.0045, half: (0.0113, 0.0305) },
    Mag { from: (0.098, -0.020), to: (0.157, -0.190), bends: 0.017, half: (0.0130, 0.0315) },
    Mag { from: (0.1235, -0.030), to: (0.1275, -0.216), bends: 0.000, half: (0.0133, 0.0215) },
    Mag { from: (0.093, -0.030), to: (0.098, -0.116), bends: 0.001, half: (0.0122, 0.0365) },
];

pub const LONGER: f32 = 1.32;

/// The magazine of a gun, where it sits in it; `longer`: one that holds more.
pub fn magazine(gun: usize, longer: bool) -> &'static Body {
    magazine_of(gun, if longer { LONGER } else { 1.0 })
}

/// The same of any length, as so many times the common one of this gun (a tenth apart).
pub fn magazine_of(gun: usize, length: f32) -> &'static Body {
    static ALL: [OnceLock<Body>; 64] = [const { OnceLock::new() }; 64];
    // The common one and the longer one are just so long; the others come in tenths.
    let tenth = ((length * 10.0).round() as usize).clamp(5, 18);
    let k = if (length - 1.0).abs() < 0.04 { 0 } else if (length - LONGER).abs() < 0.04 { 1 } else { tenth - 3 };
    ALL[gun % 4 * 16 + k].get_or_init(|| {
        let g = gun % 4;
        let m = &MAGS[g];
        let more = match k { 0 => 1.0, 1 => LONGER, _ => tenth as f32 / 10.0 };
        let along = |t: f32| [0.0, m.from.1 + (m.to.1 - m.from.1) * t, m.from.0 + (m.to.0 - m.from.0) * t - m.bends * 4.0 * t * (1.0 - t)];
        let n = if g == 1 { 16 } else { 10 };
        let way: Vec<V> = (0..=n).map(|k| along(k as f32 / n as f32 * more)).collect();
        let (thick, deep) = m.half;
        // Its section, back to front along the first number: a box whose sides have grooves and raised fields.
        let section = |grooves: &[(f32, f32, f32)]| -> Vec<P> {
            let mut side = vec![(-deep, thick * 0.55), (-deep + 0.0024, thick)];
            for (mid, half, d) in grooves {
                side.extend([(mid - half - d.abs(), thick), (mid - half, thick - d), (mid + half, thick - d), (mid + half + d.abs(), thick)]);
            }
            side.extend([(deep - 0.0040, thick), (deep, thick * 0.45)]);
            let back: Vec<P> = side.iter().rev().map(|p| (p.0, -p.1)).collect();
            side.into_iter().chain(back).map(|p| (-p.0, p.1)).collect()
        };
        let grooves: &[(f32, f32, f32)] = match g {
            0 => &[(-0.0180, 0.0020, 0.0010), (-0.0060, 0.0050, 0.0007), (0.0140, 0.0070, 0.0007)],
            1 => &[(-0.0215, 0.0016, -0.0014), (0.0060, 0.0016, -0.0014), (0.0190, 0.0016, -0.0014)],
            2 => &[(-0.0060, 0.0050, 0.0012)],
            _ => &[(-0.0160, 0.0030, 0.0010), (0.0160, 0.0030, 0.0010)],
        };
        let x = [1.0, 0.0, 0.0];
        let dress = if g % 2 == 0 { Dress::Shell } else { Dress::Blued };
        let mut s = Shop::default();
        s.of(dress, FAR, |w| {
            w.drawn(&section(grooves), &way, x, &|_| 1.0, 0.0010);
            let (end, before) = (along(more), along(more - 0.06));
            let down = super::solid::unit(super::solid::sub(end, before));
            // The floor, a little larger, with a lip before.
            let plate: Vec<P> = bowed(&[(deep + 0.0016, thick + 0.0014, 0.002), (deep + 0.0016, -thick - 0.0014, 0.002), (-deep - 0.0040, -thick - 0.0014, 0.003), (-deep - 0.0040, thick + 0.0014, 0.003)]);
            w.drawn(&plate, &[add(end, mul(down, -0.0030)), add(end, mul(down, if g == 0 { 0.0060 } else { 0.0030 }))], x, &|_| 1.0, 0.0012);
        });
        s.of(dress, MID, |w| {
            let at = |t: f32| (along(t), super::solid::unit(super::solid::sub(along(t + 0.01), along(t - 0.01))));
            match g {
                0 => {
                    // Ribs across its lower half for a hand in the rain.
                    for k in 0..7 {
                        let (p, d) = at(more * (0.50 + 0.065 * k as f32));
                        w.drawn(&oblong((-0.0020, 0.0), (deep - 0.0070, thick + 0.0012), 0.001), &[add(p, mul(d, -0.0022)), add(p, mul(d, 0.0022))], x, &|_| 1.0, 0.0008);
                    }
                }
                1 => {
                    // The spine at its back, and the ridge before that catches in the gun.
                    let line = |off: f32, from: f32, to: f32| (0..=12).map(|k| { let (p, d) = at(from + (to - from) * k as f32 / 12.0); add(p, mul([0.0, -d[2], d[1]], off)) }).collect::<Vec<V>>();
                    w.strip(&line(deep - 0.0005, 0.06, more - 0.02), x, (0.0018, 0.0058), 0.0012);
                    for k in 0..3 {
                        let (p, d) = at(more * (0.30 + 0.20 * k as f32));
                        w.drawn(&oblong((0.0, 0.0), (deep - 0.0060, thick + 0.0013), 0.001), &[add(p, mul(d, -0.0026)), add(p, mul(d, 0.0026))], x, &|_| 1.0, 0.0007);
                    }
                }
                _ => {
                    for k in 0..3 {
                        let (p, d) = at(more * (0.42 + 0.20 * k as f32));
                        w.drawn(&oblong((0.0, 0.0), (deep - 0.0050, thick + 0.0010), 0.001), &[add(p, mul(d, -0.0030)), add(p, mul(d, 0.0030))], x, &|_| 1.0, 0.0006);
                    }
                }
            }
        });
        if g != 1 {
            // Holes through which one counts what is left.
            s.of(Dress::Hole, NEAR, |w| {
                for k in 0..if g == 2 { 5 } else { 3 } {
                    let (p, q) = (along(more * (0.45 + 0.12 * k as f32)), deep * 0.72);
                    w.twice(|w, s| w.bar(add(p, [s * (thick - 0.0014), 0.0, -q]), add(p, [s * (thick + 0.0003), 0.0, -q]), 0.0016, 8));
                }
            });
        }
        s.done()
    })
}

/// The middle of its magazine well up to its end, for what is put beside it.
pub fn end_of_magazine(gun: usize, longer: bool) -> V {
    let m = &MAGS[gun % 4];
    let (a, b) = ([0.0, m.from.1, m.from.0], [0.0, m.to.1, m.to.0]);
    lerp(a, b, if longer { LONGER } else { 1.0 })
}
