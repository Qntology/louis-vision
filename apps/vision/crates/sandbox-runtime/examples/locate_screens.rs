//! Where does the app's own locator ([`Gemma2Locator`]) find what a sentence names on a picture that comes from outside?
//!
//!   locate_screens MODEL_DIR HEAD_DIR ASKED.jsonl BESIDE.jsonl FOUND.jsonl [PIECES…]
//!
//! A line of ASKED holds `id`, `picture` (a file) and `say`. It holds no truth: whoever counts keeps that. For every line and every number of
//! pieces FOUND gets the point as shares of the picture and how well every piece fits, row by row. PIECES is `app` (the dense patch head on
//! its grid of 288 x 192), a number (the head with at most so many pieces) or `tokens280` (the encoder's own, at most so many). Every sentence is asked alone, so no other question of the same picture helps it.
//! `screen560` is what the app's window asks (`find_on_picture`): the same tokens, and the answer is the middle of a thing that is drawn there.
//! With `+beside` behind it (`app+beside`) the sentences of BESIDE, ordinary ones that belong to no picture, are asked with it: the locator
//! compares names with each other, as it does for the robot, and a piece that is close to every sentence no longer wins.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use lv_core::gemma_embed::{GemmaEmbedder, GemmaLoadOptions, SwitchingPolicy};
use premium_discount_distill::heads::{DensePatchHeadConfig, GemmaDensePatchHead};
use sandbox_runtime::vision_compat::{Gemma2Locator, LabelPrompt, Pieces, Rgb, SemanticLocator};
use serde_json::{json, Value};

/// Sentences that become vectors in one go
const MANY: usize = 64;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [model, head, asked, beside, found, pieces @ ..] = &args[..] else { return Err(anyhow!("locate_screens MODEL_DIR HEAD_DIR ASKED.jsonl BESIDE.jsonl FOUND.jsonl [PIECES…]")) };
    let asked: Vec<Value> = std::fs::read_to_string(asked)?.lines().filter(|line| !line.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
    let beside: Vec<String> = std::fs::read_to_string(beside)?.lines().filter(|line| !line.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
    let word = |ask: &Value, key: &str| ask[key].as_str().map(str::to_owned).ok_or_else(|| anyhow!("a line without {key}"));
    let device = lv_core::device::select_device()?;
    let name = lv_core::device::device_label(&device);
    // the same settings as the app's `gemma_engine`
    let options = GemmaLoadOptions { switching: SwitchingPolicy::StrictThreeWay, ..Default::default() };
    let embedder = Arc::new(GemmaEmbedder::load_with_on(Path::new(model), options, device.clone())?);
    let file = Path::new(head).join("gemma_dense_patch_head.safetensors");
    let head = Arc::new(GemmaDensePatchHead::from_safetensors(&file, DensePatchHeadConfig::default(), &device).with_context(|| file.display().to_string())?);
    let mut eyes = Gemma2Locator::new(embedder, head, name.as_str());
    println!("SCREENS opened on {name}, space {}, eyes {}", eyes.embedder.space_tag(), eyes.mode());
    let mut says: Vec<String> = asked.iter().map(|ask| word(ask, "say")).collect::<Result<_>>()?;
    says.extend(beside.iter().cloned());
    says.sort();
    says.dedup();
    let label = |say: &str| LabelPrompt { id: say.to_owned(), prompts: vec![say.to_owned()], negatives: Vec::new() };
    for some in says.chunks(MANY) {
        eyes.warm_labels(&some.iter().map(|say| label(say)).collect::<Vec<_>>())?;
    }
    println!("SCREENS {} sentences are vectors", eyes.anchor_cache.len());
    let own = eyes.max_patches;
    let mut out = std::io::BufWriter::new(std::fs::File::create(found)?);
    let settings: Vec<String> = if pieces.is_empty() { vec!["app".into()] } else { pieces.to_vec() };
    for setting in &settings {
        let (grid, company) = setting.strip_suffix("+beside").map_or((setting.as_str(), &[][..]), |grid| (grid, &beside[..]));
        let screen: Option<usize> = grid.strip_prefix("screen").map(str::parse).transpose()?;
        if screen.is_some() {
            println!("SCREENS {setting}: the things that are drawn on a picture are the places");
        }
        let grid = if screen.is_some() { "app" } else { grid };
        eyes.pieces = grid.strip_prefix("tokens").map_or(Ok(Pieces::Head), |most| most.parse().map(Pieces::Tokens))?;
        eyes.max_patches = if grid == "app" || eyes.pieces != Pieces::Head { own } else { grid.parse()? };
        let (started, mut seen, mut last) = (Instant::now(), 0usize, None::<(String, Rgb)>);
        for ask in &asked {
            let (picture, say) = (word(ask, "picture")?, word(ask, "say")?);
            if last.as_ref().is_none_or(|(path, _)| *path != picture) {
                // the pictures have no ending that tells what they are
                let open = image::load_from_memory(&std::fs::read(&picture)?).with_context(|| picture.clone())?.to_rgb8();
                last = Some((picture, Rgb::new(open.width(), open.height(), open.into_raw())));
            }
            let Some((_, rgb)) = &last else { continue };
            if let Some(most) = screen {
                let row = match eyes.on_screen(rgb, &say, most)? {
                    Some(p) => json!({"id": ask["id"], "pieces": setting, "x": p.x, "y": p.y, "score": p.score, "thing": p.thing, "columns": p.heat.cols, "rows": p.heat.rows, "fits": p.heat.values}),
                    None => json!({"id": ask["id"], "pieces": setting}),
                };
                seen += usize::from(row.get("x").is_some());
                writeln!(out, "{row}")?;
                continue;
            }
            let names: Vec<LabelPrompt> = std::iter::once(&say).chain(company.iter().filter(|other| **other != say)).map(|name| label(name)).collect();
            let points = eyes.locate(rgb, &names)?;
            let point = points.iter().find(|point| point.label == say);
            let row = match point {
                Some(p) => json!({"id": ask["id"], "pieces": setting, "x": p.px / rgb.width as f32, "y": p.py / rgb.height as f32, "score": p.score,
                                  "columns": p.heat.cols, "rows": p.heat.rows, "fits": p.heat.values}),
                None => json!({"id": ask["id"], "pieces": setting}),
            };
            seen += usize::from(point.is_some());
            writeln!(out, "{row}")?;
        }
        println!("SCREENS {setting}: {seen} of {} sentences got a point, {:.0} ms each", asked.len(), started.elapsed().as_secs_f64() * 1000.0 / asked.len().max(1) as f64);
    }
    out.flush()?;
    println!("SCREENS_END");
    lv_core::device::rocm_exit_now_if_used(0);
    Ok(())
}
