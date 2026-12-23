//! Token vectors of many short texts, for teaching a head that compares by dot product.
//!
//!   dump_texts MODEL_DIR TEXTS.jsonl OUT [--taps 5,11,17] [--role document|query|similarity|factcheck] [--sentence-only]
//!
//! TEXTS holds one JSON string per line. `--sentence-only` leaves out the token vectors.
//! Writes, little-endian:
//!   OUT.tok.f16   f16 [all tokens, taps + 1, 512]  after each tapped layer, then after the final norm
//!   OUT.len.u32   u32 [texts]                      tokens of each text, begin and end marks included
//!   OUT.ids.u32   u32 [all tokens]
//!   OUT.emb.f32   f32 [texts, 768]                 the usual embedding (mean, projection, unit length)
//!   OUT.json      how many leading tokens belong to the prompt, and the layers

use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Instant;

use anyhow::{anyhow, Result};
use candle_core::{DType, Tensor};
use lv_core::gemma_embed::{weights_file, with_prompt, GemmaTextModel, Role, BOS_ID, EOS_ID, TOKENIZER_FILE};
use tokenizers::Tokenizer;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let option = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let taps: Vec<usize> = option("--taps").map_or(Ok(Vec::new()), |t| t.split(',').map(str::parse).collect())?;
    let role = match option("--role").as_deref() {
        None | Some("document") => Role::Document,
        Some("query") => Role::Query,
        Some("similarity") => Role::Similarity,
        Some("factcheck") => Role::FactCheck,
        Some(other) => return Err(anyhow!("unknown role {other}")),
    };
    let (dir, out) = (Path::new(&args[0]), &args[2]);
    let sentence_only = args.iter().any(|a| a == "--sentence-only");
    let device = lv_core::device::select_device()?;
    let model = GemmaTextModel::load(&weights_file(dir).ok_or_else(|| anyhow!("no weights in {}", dir.display()))?, &device, true)?;
    let tokenizer = Tokenizer::from_file(dir.join(TOKENIZER_FILE)).map_err(|e| anyhow!("{e}"))?;
    let encode = |text: &str| -> Result<Vec<u32>> {
        let ids = tokenizer.encode(text, false).map_err(|e| anyhow!("{e}"))?;
        Ok([&[BOS_ID], ids.get_ids(), &[EOS_ID]].concat())
    };
    // What two different texts have in common at the start is the prompt.
    let (a, b) = (encode(&with_prompt(role, "x"))?, encode(&with_prompt(role, "7"))?);
    let prompt = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let open = |name: &str| std::fs::File::create(format!("{out}.{name}")).map(std::io::BufWriter::new);
    let (mut tok, mut len, mut ids_out, mut emb) = (open("tok.f16")?, open("len.u32")?, open("ids.u32")?, open("emb.f32")?);
    let start = Instant::now();
    let mut n = 0;
    for line in std::io::BufReader::new(std::fs::File::open(&args[1])?).lines() {
        let text: String = serde_json::from_str(&line?)?;
        let ids = encode(&with_prompt(role, &text))?;
        let mut layers: Vec<Tensor> = Vec::new();
        let last = model.forward_embeds_with(&model.token_embeddings(&ids)?.unsqueeze(0)?, &mut |i, h| {
            if taps.contains(&i) {
                layers.push(h.clone());
            }
            Ok(())
        })?;
        for v in model.embed_hidden(&last)? {
            emb.write_all(&v.to_le_bytes())?;
        }
        n += 1;
        if sentence_only {
            continue;
        }
        layers.push(last);
        let all = Tensor::stack(&layers.iter().map(|h| h.squeeze(0)).collect::<candle_core::Result<Vec<_>>>()?, 1)?;
        for v in all.to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()? {
            tok.write_all(&half::f16::from_f32(v).to_le_bytes())?;
        }
        len.write_all(&(ids.len() as u32).to_le_bytes())?;
        for id in &ids {
            ids_out.write_all(&id.to_le_bytes())?;
        }
    }
    for file in [&mut tok, &mut len, &mut ids_out, &mut emb] {
        file.flush()?;
    }
    std::fs::write(format!("{out}.json"), serde_json::json!({ "texts": n, "prompt_tokens": prompt, "layers": taps, "width": 512 }).to_string())?;
    println!("{n} texts, {prompt} prompt tokens, {:.1} ms each on {}", start.elapsed().as_secs_f64() * 1000.0 / n.max(1) as f64, lv_core::device::device_label(&device));
    lv_core::device::rocm_exit_now_if_used(0);
    Ok(())
}
