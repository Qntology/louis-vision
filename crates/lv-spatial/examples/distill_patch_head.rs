//! Distil TIPSv2 into EmbeddingGemma 2 on synthetic pictures, on this machine's GPU.
//!
//!   distill_patch_head OUT.safetensors STEPS OPEN|- TAP=TEACHER [TAP=TEACHER ...] \
//!     [--init HEAD.safetensors] [--batch 14] [--lr 0.0015] [--check TAP=TEACHER ...]
//!
//! TAP and TEACHER are the files written by `dump_patches gemma` and `dump_patches tips` for
//! the same pictures on a 30 x 40 grid (whole, or both `--compact`). OPEN names the patches a perforated pass computes (a
//! file of 1200 characters, `1` open); `-` opens all.
//!
//! Only `GemmaDensePatchHead` is trained: the arithmetic below is the arithmetic of
//! `premium_discount_distill::heads`, and the output loads there as it is. Loss: cosine to the
//! teacher, cosine after taking away the teacher's average patch (otherwise that average hides
//! the differences between patches), and the patch-to-patch similarities (Gram matrix).
//! `tools/distill/distill_patch_head_tipsv2.py` describes the same idea for another head.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::time::Instant;

use anyhow::{bail, Context, Result};
use candle_core::{DType, Device, Tensor, Var, D};
use candle_nn::optim::{AdamW, Optimizer, ParamsAdamW};

const DIM: usize = 768;
const HEADS: usize = 4;
const MLP: usize = 2304;
const GRID: (usize, usize) = (30, 40);
const PATCHES: usize = GRID.0 * GRID.1;

struct Rand(u64);

impl Rand {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
    }
}

/// One set of pictures: student input and teacher output.
struct Pair {
    tap: File,
    teacher: File,
    pictures: usize,
    /// Where the open patches are in a picture of the file, and how many it holds.
    places: Vec<usize>,
    held: usize,
}

impl Pair {
    fn open(names: &str, open: &[usize]) -> Result<Self> {
        let (tap, teacher) = names.split_once('=').context("expected TAP=TEACHER")?;
        // `dump_patches --compact` files end in `.oN` for N open patches.
        let compact = tap.ends_with(&format!(".o{}", open.len()));
        if compact != teacher.ends_with(&format!(".o{}", open.len())) {
            bail!("{names}: one file is compact, the other is not");
        }
        let (places, held) = if compact { ((0..open.len()).collect(), open.len()) } else { (open.to_vec(), PATCHES) };
        let file = |p: &str| File::open(p).with_context(|| format!("opening {p}"));
        let (tap, teacher) = (file(tap)?, file(teacher)?);
        let pictures = tap.metadata()?.len().min(teacher.metadata()?.len()) as usize / (held * DIM * 2);
        Ok(Pair { tap, teacher, pictures, places, held })
    }

    /// The open patches of one picture, appended to student and teacher values.
    fn read(&mut self, picture: usize, x: &mut Vec<f32>, t: &mut Vec<f32>) -> Result<()> {
        let mut bytes = vec![0u8; self.held * DIM * 2];
        for (file, out) in [(&mut self.tap, x), (&mut self.teacher, t)] {
            file.seek(SeekFrom::Start((picture * bytes.len()) as u64))?;
            file.read_exact(&mut bytes)?;
            for p in &self.places {
                out.extend(bytes[p * DIM * 2..(p + 1) * DIM * 2].chunks_exact(2).map(|b| half::f16::from_le_bytes([b[0], b[1]]).to_f32()));
            }
        }
        Ok(())
    }
}

struct Head {
    vars: HashMap<&'static str, Var>,
    /// Neighbour of every open patch in each of the 9 directions; `open.len()` stands for none.
    around: Vec<Tensor>,
    /// `9 / open neighbours` per open patch, `[1, patches, 1]`.
    scale: Tensor,
}

const SHAPES: [(&str, &[usize]); 16] = [
    ("tap_norm.weight", &[DIM]),
    ("dw_conv.weight", &[9, DIM]),
    ("dw_conv.bias", &[DIM]),
    ("local_gate", &[DIM]),
    ("map.q_probe", &[HEADS, DIM / HEADS]),
    ("map.v_proj.weight", &[DIM, DIM]),
    ("map.v_proj.bias", &[DIM]),
    ("map.k_proj.weight", &[DIM, DIM]),
    ("map.k_proj.bias", &[DIM]),
    ("map.out_proj.weight", &[DIM, DIM]),
    ("map.out_proj.bias", &[DIM]),
    ("ctx_proj.weight", &[DIM, DIM]),
    ("mlp.fc1.weight", &[MLP, DIM]),
    ("mlp.fc1.bias", &[MLP]),
    ("mlp.fc2.weight", &[DIM, MLP]),
    ("mlp.fc2.bias", &[DIM]),
];

impl Head {
    fn new(init: Option<&str>, open: &[usize], device: &Device) -> Result<Self> {
        let given = init.map(|p| candle_core::safetensors::load(p, &Device::Cpu)).transpose()?;
        let mut rng = Rand(0x9E37_79B9_7F4A_7C15);
        let mut vars = HashMap::new();
        for (name, shape) in SHAPES {
            let n: usize = shape.iter().product();
            let values: Vec<f32> = match &given {
                Some(t) => t.get(name).with_context(|| format!("no {name} in the initial head"))?.to_dtype(DType::F32)?.flatten_all()?.to_vec1()?,
                None => match name {
                    "tap_norm.weight" => vec![1.0; n],
                    "dw_conv.weight" => (0..n).map(|i| if i / DIM == 4 { 0.2 } else { 0.0 }).collect(),
                    "map.q_probe" => (0..n).map(|_| rng.unit() * 0.3).collect(),
                    "map.v_proj.weight" | "map.k_proj.weight" | "map.out_proj.weight" | "mlp.fc1.weight" => (0..n).map(|_| rng.unit() / (DIM as f32).sqrt()).collect(),
                    _ => vec![0.0; n],
                },
            };
            vars.insert(name, Var::from_tensor(&Tensor::from_vec(values, shape, device)?)?);
        }
        let mut place = vec![open.len(); PATCHES];
        open.iter().enumerate().for_each(|(i, p)| place[*p] = i);
        let mut count = vec![0.0f32; open.len()];
        let mut around = Vec::new();
        for (dr, dc) in (-1..=1).flat_map(|r| (-1..=1).map(move |c| (r, c))) {
            let index: Vec<u32> = open.iter().enumerate().map(|(i, p)| {
                let (r, c) = ((p / GRID.1) as i32 + dr, (p % GRID.1) as i32 + dc);
                let inside = r >= 0 && c >= 0 && r < GRID.0 as i32 && c < GRID.1 as i32;
                let to = if inside { place[r as usize * GRID.1 + c as usize] } else { open.len() };
                count[i] += f32::from(u8::from(to < open.len()));
                to as u32
            }).collect();
            around.push(Tensor::from_vec(index, open.len(), device)?);
        }
        let scale = Tensor::from_vec(count.iter().map(|c| 9.0 / c).collect::<Vec<_>>(), (1, open.len(), 1), device)?;
        Ok(Head { vars, around, scale })
    }

    fn linear(&self, name: &'static str, bias: Option<&'static str>, x: &Tensor) -> Result<Tensor> {
        let (b, n, d) = x.dims3()?;
        let y = x.reshape((b * n, d))?.matmul(&self.vars[name].t()?)?;
        let y = match bias {
            Some(bias) => y.broadcast_add(self.vars[bias].as_tensor())?,
            None => y,
        };
        let out = y.dim(1)?;
        Ok(y.reshape((b, n, out))?)
    }

    /// `(patches, pooled)` before the final normalisation. `x`: `[pictures, open, DIM]`; only
    /// the patches in `keep` go past the neighbour mix.
    fn forward(&self, x: &Tensor, keep: Option<&Tensor>) -> Result<(Tensor, Tensor)> {
        let (b, n, _) = x.dims3()?;
        // Everything up to here has no weights: no gradient is needed through it.
        let unit = x.broadcast_mul(&(x.sqr()?.mean_keepdim(D::Minus1)? + 1e-6)?.powf(-0.5)?)?.detach();
        let padded = Tensor::cat(&[&unit, &Tensor::zeros((b, 1, DIM), DType::F32, x.device())?], 1)?;
        let pick = |t: &Tensor| -> Result<Tensor> { Ok(match keep { Some(k) => t.index_select(k, 1)?, None => t.clone() }) };
        let norm = self.vars["tap_norm.weight"].as_tensor();
        let mut mixed: Option<Tensor> = None;
        for (k, index) in self.around.iter().enumerate() {
            let index = match keep { Some(p) => index.index_select(p, 0)?, None => index.clone() };
            let w = (self.vars["dw_conv.weight"].narrow(0, k, 1)?.squeeze(0)? * norm)?;
            let part = padded.index_select(&index, 1)?.detach().broadcast_mul(&w)?;
            mixed = Some(match mixed { Some(m) => (m + part)?, None => part });
        }
        let scale = match keep { Some(p) => self.scale.index_select(p, 1)?, None => self.scale.clone() };
        let mixed = mixed.expect("nine directions").broadcast_mul(&scale)?.broadcast_add(self.vars["dw_conv.bias"].as_tensor())?;
        let gate = candle_nn::ops::sigmoid(self.vars["local_gate"].as_tensor())?;
        let x = (pick(&unit)?.broadcast_mul(norm)? + mixed.broadcast_mul(&gate)?)?;
        let m = if keep.is_some() { x.dim(1)? } else { n };
        let hd = DIM / HEADS;
        let v = self.linear("map.v_proj.weight", Some("map.v_proj.bias"), &x)?;
        let k = self.linear("map.k_proj.weight", Some("map.k_proj.bias"), &x)?;
        // Scores of the four probes: sum over each head's share of the dimensions.
        let probe = self.vars["map.q_probe"].reshape((1, 1, DIM))?;
        let scores = (k.broadcast_mul(&probe)?.reshape((b, m, HEADS, hd))?.sum(3)? / (hd as f64).sqrt())?;
        let weight = candle_nn::ops::softmax(&scores, 1)?.unsqueeze(3)?;
        let pooled = v.reshape((b, m, HEADS, hd))?.broadcast_mul(&weight)?.sum(1)?.reshape((b, 1, DIM))?;
        let pooled = self.linear("map.out_proj.weight", Some("map.out_proj.bias"), &pooled)?;
        let base = self.linear("map.out_proj.weight", Some("map.out_proj.bias"), &v)?;
        let base = base.broadcast_add(&self.linear("ctx_proj.weight", None, &pooled.detach())?)?;
        let up = self.linear("mlp.fc1.weight", Some("mlp.fc1.bias"), &base)?.gelu()?;
        Ok(((base + self.linear("mlp.fc2.weight", Some("mlp.fc2.bias"), &up)?)?, pooled))
    }
}

fn unit(x: &Tensor) -> Result<Tensor> {
    Ok(x.broadcast_mul(&(x.sqr()?.sum_keepdim(D::Minus1)? + 1e-8)?.powf(-0.5)?)?)
}

fn cosine(a: &Tensor, b: &Tensor) -> Result<Tensor> {
    Ok((a * b)?.sum(D::Minus1)?.mean_all()?)
}

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut option = |name: &str| args.iter().position(|a| a == name).map(|i| { args.remove(i); args.remove(i) });
    let (init, batch, lr) = (option("--init"), option("--batch"), option("--lr"));
    let mut checks = Vec::new();
    while let Some(c) = option("--check") {
        checks.push(c);
    }
    if args.len() < 4 {
        bail!("usage: distill_patch_head OUT STEPS OPEN|- TAP=TEACHER ... [--init HEAD] [--batch N] [--lr X] [--check TAP=TEACHER ...]");
    }
    let (steps, batch): (usize, usize) = (args[1].parse()?, batch.map_or(Ok(14), |b| b.parse())?);
    let lr: f64 = lr.map_or(Ok(1.5e-3), |v| v.parse())?;
    let open: Vec<usize> = match args[2].as_str() {
        "-" => (0..PATCHES).collect(),
        file => std::fs::read_to_string(file)?.chars().filter(|c| matches!(c, '0' | '1')).enumerate().filter(|(_, c)| *c == '1').map(|(i, _)| i).collect(),
    };
    let mut sets = args[3..].iter().map(|a| Pair::open(a, &open)).collect::<Result<Vec<_>>>()?;
    let mut checks = checks.into_iter().map(|c| Ok((c.clone(), Pair::open(&c, &open)?))).collect::<Result<Vec<_>>>()?;
    let device = lv_core::device::select_device()?;
    let total: usize = sets.iter().map(|s| s.pictures).sum();
    println!("{total} pictures, {} of {PATCHES} patches open, on {}", open.len(), lv_core::device::device_label(&device));
    let mut rng = Rand(0x1234_5678_9ABC_DEF1);
    let load = |sets: &mut [Pair], rng: &mut Rand, count: usize| -> Result<(Tensor, Tensor)> {
        let (mut x, mut t) = (Vec::with_capacity(count * open.len() * DIM), Vec::with_capacity(count * open.len() * DIM));
        for _ in 0..count {
            let mut i = rng.below(total);
            let set = sets.iter_mut().find(|s| { let here = i < s.pictures; if !here { i -= s.pictures; } here }).expect("a set");
            set.read(i, &mut x, &mut t)?;
        }
        let shape = (count, open.len(), DIM);
        Ok((Tensor::from_vec(x, shape, &device)?, unit(&Tensor::from_vec(t, shape, &device)?)?))
    };
    let (_, some) = load(&mut sets, &mut rng, 40)?;
    let average = some.mean(1)?.mean(0)?.reshape((1, 1, DIM))?;
    let head = Head::new(init.as_deref(), &open, &device)?;
    let vars: Vec<Var> = SHAPES.iter().map(|(n, _)| head.vars[n].clone()).collect();
    let mut ema: Vec<Tensor> = vars.iter().map(|v| v.as_tensor().copy()).collect::<candle_core::Result<_>>()?;
    let mut adam = AdamW::new(vars.clone(), ParamsAdamW { lr, beta1: 0.9, beta2: 0.98, eps: 1e-8, weight_decay: 0.01 })?;
    let start = Instant::now();
    let few = (open.len() / 3).max(1);
    for step in 0..steps {
        let u = step as f64 / steps as f64;
        adam.set_learning_rate(lr * ((step + 1) as f64 / 80.0).min(1.0) * (0.01 + 0.99 * 0.5 * (1.0 + (std::f64::consts::PI * u).cos())));
        let (x, t) = load(&mut sets, &mut rng, batch)?;
        let (p, pooled) = head.forward(&x, None)?;
        let s = unit(&p)?;
        let (sc, tc) = (unit(&s.broadcast_sub(&average)?)?, unit(&t.broadcast_sub(&average)?)?);
        let some: Vec<u32> = (0..few).map(|_| rng.below(open.len()) as u32).collect();
        let some = Tensor::from_vec(some, few, &device)?;
        let gram = |v: &Tensor| -> Result<Tensor> { let v = v.index_select(&some, 1)?.contiguous()?; Ok(v.matmul(&v.transpose(1, 2)?.contiguous()?)?) };
        let shape = (gram(&sc)? - gram(&tc)?)?.sqr()?.mean_all()?;
        let (plain, centred) = (cosine(&s, &t)?, cosine(&sc, &tc)?);
        let whole = cosine(&unit(&pooled)?, &unit(&t.mean_keepdim(1)?)?)?;
        // Keep the raw length of the vectors in a sane range; the runtime checks it.
        let length = ((p.sqr()?.sum(D::Minus1)? + 1e-6)?.log()? * 0.5)?;
        let drift = (length - 3.0)?.sqr()?.mean_all()?;
        let loss = (((shape * 0.5)? - &plain)? - &centred)?;
        let loss = ((loss - (whole * 0.1)?)? + (drift * 1e-3)?)?;
        adam.backward_step(&loss)?;
        let keep = 0.99f64.min(step as f64 / (step as f64 + 10.0));
        for (e, v) in ema.iter_mut().zip(&vars) {
            *e = ((&*e * keep)? + (v.as_tensor() * (1.0 - keep))?)?.detach();
        }
        if (step + 1) % 200 == 0 || step == 9 {
            println!("{} {:.0} s  cosine {:.4}  centred {:.4}", step + 1, start.elapsed().as_secs_f64(), plain.to_scalar::<f32>()?, centred.to_scalar::<f32>()?);
        }
    }
    for (e, v) in ema.iter().zip(&vars) {
        v.set(e)?;
    }
    let (mut low, mut high) = (f32::MAX, 0.0f32);
    for (name, set) in &mut checks {
        let (mut plain, mut centred, mut n) = (0.0, 0.0, 0);
        for i in (0..set.pictures).step_by((set.pictures / 40).max(1)) {
            let (mut x, mut t) = (Vec::new(), Vec::new());
            set.read(i, &mut x, &mut t)?;
            let shape = (1, open.len(), DIM);
            let t = unit(&Tensor::from_vec(t, shape, &device)?)?;
            let p = head.forward(&Tensor::from_vec(x, shape, &device)?, None)?.0;
            let lengths = p.sqr()?.sum(D::Minus1)?.sqrt()?.flatten_all()?.to_vec1::<f32>()?;
            (low, high) = lengths.iter().fold((low, high), |(l, h), v| (l.min(*v), h.max(*v)));
            let s = unit(&p)?;
            plain += cosine(&s, &t)?.to_scalar::<f32>()?;
            centred += cosine(&unit(&s.broadcast_sub(&average)?)?, &unit(&t.broadcast_sub(&average)?)?)?.to_scalar::<f32>()?;
            n += 1;
        }
        println!("held out {name}: cosine {:.4}  centred {:.4}", plain / n as f32, centred / n as f32);
    }
    let mut out: HashMap<String, Tensor> = SHAPES.iter().map(|(n, _)| Ok((n.to_string(), head.vars[n].as_tensor().to_device(&Device::Cpu)?))).collect::<Result<_>>()?;
    let bounds = if high > 0.0 { vec![(low * 0.3).max(1e-3), high * 3.0] } else { vec![1e-3, 1e3] };
    out.insert("watchdog_bounds".into(), Tensor::from_vec(bounds, 2, &Device::Cpu)?);
    candle_core::safetensors::save(&out, &args[0])?;
    println!("{steps} steps in {:.0} s, lengths {low:.2} to {high:.2}, written {}", start.elapsed().as_secs_f64(), args[0]);
    lv_core::device::rocm_exit_now_if_used(0);
    Ok(())
}
