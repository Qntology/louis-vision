//! Reads the labels the lexicon does not know with the embedding model of this machine.
//!
//! The model is opened when the first document has such a label and stays open for the next ones. Without the model the
//! lexicon reads, and the look of a value where only one field is possible; nothing is fetched here and nothing leaves
//! the machine.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::{Context, Result};
use lv_core::gemma_embed::{weights_file, with_prompt, EmbedMode, GemmaEmbedder, GemmaPart, Role};
use lv_domain::formats::{complete_facts, ExtractedDomainFacts};

/// The embedding model of this machine. It is opened when it is first needed and then serves everything that reads meanings:
/// the labels and the search. Two copies would not fit beside each other on a small graphics card.
pub struct LocalModel {
    dir: PathBuf,
    opened: OnceLock<GemmaEmbedder>,
    opening: Mutex<()>,
}

impl LocalModel {
    pub fn in_folder(dir: PathBuf) -> Arc<Self> {
        Arc::new(Self { dir, opened: OnceLock::new(), opening: Mutex::new(()) })
    }

    /// The model the three projects share, if it is on this machine.
    pub fn on_this_machine() -> Option<Arc<Self>> {
        premium_discount_manifest::models::Store::open().find(&["embeddinggemma-2"], |dir| weights_file(dir).is_some()).map(Self::in_folder)
    }

    pub fn get(&self) -> Result<&GemmaEmbedder> {
        let _one_at_a_time = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
        if self.opened.get().is_none() {
            let model = GemmaEmbedder::load(&self.dir).with_context(|| format!("load {}", self.dir.display()))?;
            let _ = self.opened.set(model);
        }
        Ok(self.opened.get().expect("opened a line above"))
    }
}

/// Turns texts into unit vectors.
type Embed = Box<dyn FnMut(&[String]) -> Result<Vec<Vec<f32>>> + Send>;
type Open = Box<dyn Fn() -> Result<Embed> + Send + Sync>;

#[derive(Default)]
struct Opened {
    embed: Option<Embed>,
    /// The words of the fields come back with every document of the same kind.
    known: HashMap<String, Vec<f32>>,
}

pub struct LabelReader {
    open: Option<Open>,
    opened: Mutex<Opened>,
}

impl LabelReader {
    /// Only the lexicon and the look of the values read.
    pub fn without_model() -> Self {
        Self { open: None, opened: Mutex::default() }
    }

    pub fn with(open: impl Fn() -> Result<Embed> + Send + Sync + 'static) -> Self {
        Self { open: Some(Box::new(open)), opened: Mutex::default() }
    }

    pub fn with_model_in(dir: PathBuf) -> Self {
        Self::with_model(LocalModel::in_folder(dir))
    }

    pub fn with_model(model: Arc<LocalModel>) -> Self {
        Self::with(move || {
            let model = Arc::clone(&model);
            Ok(Box::new(move |texts: &[String]| {
                let model = model.get()?;
                let prompts: Vec<String> = texts.iter().map(|text| with_prompt(Role::Similarity, text)).collect();
                let parts: Vec<[GemmaPart<'_>; 1]> = prompts.iter().map(|text| [GemmaPart::Text(text)]).collect();
                let batch: Vec<&[GemmaPart<'_>]> = parts.iter().map(|part| part.as_slice()).collect();
                model.embed_batch_parts(&batch, EmbedMode::CanonicalFull, None)
            }) as Embed)
        })
    }

    /// The embedding model the three projects share, if it is on this machine.
    pub fn on_this_machine() -> Self {
        LocalModel::on_this_machine().map_or_else(Self::without_model, Self::with_model)
    }

    /// Adds what the left over labels of `text` say to `facts`. True when the model was asked.
    pub fn complete(&self, text: &str, facts: &mut ExtractedDomainFacts) -> Result<bool> {
        let mut asked = false;
        complete_facts(facts, text, |texts| {
            let Some(open) = &self.open else { return Ok(Vec::new()) };
            asked = true;
            let mut opened = self.opened.lock().unwrap_or_else(PoisonError::into_inner);
            let Opened { embed, known } = &mut *opened;
            let new: Vec<String> = texts.iter().filter(|text| !known.contains_key(*text)).cloned().collect();
            if !new.is_empty() {
                let embed = match embed {
                    Some(embed) => embed,
                    None => embed.insert(open()?),
                };
                known.extend(new.iter().cloned().zip(embed(&new)?));
            }
            Ok(texts.iter().filter_map(|text| known.get(text).cloned()).collect())
        })?;
        Ok(asked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use crate::watcher::StagedLouisPipeline;

    const NOTE: &str = "<html><body><h1>Goods Received Note</h1><table><tr><td>GRN no</td><td>GR-1</td></tr><tr><td>Date</td><td>April 9, 2026</td></tr>\
                        <tr><td>Order reference</td><td>PO-NG-26-9226</td></tr></table></body></html>";

    /// Everything about an order points the same way, everything else in ways of its own.
    fn reader(asked: Arc<AtomicUsize>) -> LabelReader {
        LabelReader::with(move || {
            let asked = Arc::clone(&asked);
            Ok(Box::new(move |texts: &[String]| {
                asked.fetch_add(texts.len(), Ordering::SeqCst);
                Ok(texts
                    .iter()
                    .enumerate()
                    .map(|(n, text)| {
                        let mut v = vec![0.0f32; 80];
                        v[if text.to_lowercase().contains("order") { 0 } else { 1 + n % 79 }] = 1.0;
                        v
                    })
                    .collect())
            }))
        })
    }

    #[test]
    fn the_app_reads_a_label_no_lexicon_has() {
        let asked = Arc::new(AtomicUsize::new(0));
        let app = StagedLouisPipeline::new(4096).with_labels(reader(Arc::clone(&asked)));
        app.ingest_document("note.html", "html", NOTE.as_bytes()).unwrap();
        let facts = app.facts_of("note.html").unwrap();
        assert_eq!(facts.key_values.get("po_no").map(String::as_str), Some("PO-NG-26-9226"));
        assert_eq!(facts.key_values.get("gr_no").map(String::as_str), Some("GR-1"), "the lexicon still reads what it knows");
        let first = asked.load(Ordering::SeqCst);
        app.ingest_document("again.html", "html", NOTE.as_bytes()).unwrap();
        assert_eq!(asked.load(Ordering::SeqCst), first, "the same words are asked once");
    }

    #[test]
    fn without_a_model_the_lexicon_answers_alone() {
        let two = NOTE.replace("GRN no", "Our number"); // two numbers under labels nobody knows
        for app in [StagedLouisPipeline::new(4096), StagedLouisPipeline::new(4096).with_labels(LabelReader::with(|| anyhow::bail!("no weights")))] {
            app.ingest_document("note.html", "html", two.as_bytes()).unwrap();
            let facts = app.facts_of("note.html").unwrap();
            assert_eq!((facts.key_values.get("doc_date").map(String::as_str), facts.key_values.get("gr_no"), facts.key_values.get("po_no")), (Some("2026-04-09"), None, None));
        }
    }
}
