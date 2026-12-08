//! Shared SHA-256 hash-chained audit trail (`AuditChain`, `AuditEntry`) and buffered
//! reflection log writer with RAII flush guard (`ReflectionFlushGuard`, 64 KiB buffer).

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::audit::{Level, LogLine, GENESIS};

pub const REFLECTION_BUF_CAPACITY: usize = 64 * 1024;
pub const REFLECTION_BATCH_FLUSH_RECORDS: u32 = 16;
pub const REFLECTION_MAX_LOG_BYTES: u64 = 20 * 1024 * 1024;
pub const REFLECTION_MAX_ROTATED_FILES: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuditEntry {
    pub line: LogLine,
    pub prev: String,
    pub hash: String,
}

/// Append-only SHA-256 hash-chained audit trail backed by `lv_sds::audit::LogLine`.
#[derive(Debug, Clone)]
pub struct AuditChain {
    head: String,
    entries: Vec<AuditEntry>,
}

impl Default for AuditChain {
    fn default() -> Self {
        Self {
            head: GENESIS.to_string(),
            entries: Vec::new(),
        }
    }
}

impl AuditChain {
    pub fn head(&self) -> &str {
        &self.head
    }

    pub fn append(
        &mut self,
        ts: i64,
        cat: &str,
        msg: &str,
        data: Option<serde_json::Value>,
    ) -> &AuditEntry {
        let seq = self.entries.len() as u64 + 1;
        let line = LogLine {
            seq,
            ts,
            tick: None,
            cat: cat.to_string(),
            level: Level::Info,
            msg: msg.to_string(),
            data,
        };
        let hash = hash_entry(&self.head, &line);
        let entry = AuditEntry {
            line,
            prev: self.head.clone(),
            hash: hash.clone(),
        };
        self.head = hash;
        self.entries.push(entry);
        self.entries.last().expect("pushed entry")
    }

    /// Dual-hash verification across every link starting from `GENESIS`.
    /// Returns `Ok(())` when intact or `Err(broken_seq)` pointing to the first tampered entry.
    pub fn verify_broken_at(&self) -> Result<(), u64> {
        let mut prev = GENESIS.to_string();
        for e in &self.entries {
            if e.prev != prev {
                return Err(e.line.seq);
            }
            let want = hash_entry(&prev, &e.line);
            if e.hash != want {
                return Err(e.line.seq);
            }
            prev = want;
        }
        Ok(())
    }

    pub fn verify(&self) -> bool {
        self.verify_broken_at().is_ok()
    }

    pub fn entries(&self) -> &[AuditEntry] {
        &self.entries
    }

    pub fn entries_mut(&mut self) -> &mut Vec<AuditEntry> {
        &mut self.entries
    }
}

fn hash_entry(prev: &str, line: &LogLine) -> String {
    let body = serde_json::to_string(line).unwrap_or_default();
    let mut h = Sha256::new();
    h.update(prev.as_bytes());
    h.update(b":");
    h.update(body.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReflectionSyncPolicy {
    /// 64 KiB `BufWriter`, flushes every 16 records or on explicit `flush()` / RAII guard `Drop`.
    #[default]
    Batch,
    /// Flushes user-space buffer to OS page cache on every record (survives `rocm_exit_now_if_used`).
    OsFlush,
    /// Flushes buffer and calls `File::sync_all()` on every record.
    SyncAll,
}

impl ReflectionSyncPolicy {
    pub fn from_env() -> Self {
        match std::env::var("LV_REFLECTION_SYNC")
            .or_else(|_| std::env::var("LOGIS_REFLECTION_SYNC"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "always" | "sync" | "fsync" | "crash" => Self::SyncAll,
            "os" | "line" => Self::OsFlush,
            _ => Self::Batch,
        }
    }
}

/// Shifts rotated reflection files (`<path>.1 .. <path>.N`) cleanly when size cap is reached.
pub fn force_rotate_files(path: &Path, max_rotated: usize) -> std::io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let max_rotated = max_rotated.max(1);
    let p_str = path.to_string_lossy();
    let oldest = PathBuf::from(format!("{p_str}.{max_rotated}"));
    if oldest.exists() {
        let _ = std::fs::remove_file(&oldest);
    }
    for idx in (1..max_rotated).rev() {
        let src = PathBuf::from(format!("{p_str}.{idx}"));
        if src.exists() {
            let dst = PathBuf::from(format!("{p_str}.{}", idx + 1));
            std::fs::rename(&src, &dst)?;
        }
    }
    let first = PathBuf::from(format!("{p_str}.1"));
    std::fs::rename(path, &first)?;
    Ok(())
}

/// Persistent 64 KiB buffered JSONL reflection writer with 20 MB bounded rotation.
pub struct ReflectionLogWriter {
    path: PathBuf,
    writer: Option<BufWriter<File>>,
    policy: ReflectionSyncPolicy,
    unflushed_records: u32,
    written_bytes: u64,
    segment_user_bytes: u64,
    max_log_bytes: u64,
    max_rotated_files: usize,
    last_segment_hash: Option<String>,
}

impl ReflectionLogWriter {
    pub fn open(path: impl AsRef<Path>, policy: ReflectionSyncPolicy) -> std::io::Result<Self> {
        Self::open_with_limits(
            path,
            policy,
            REFLECTION_MAX_LOG_BYTES,
            REFLECTION_MAX_ROTATED_FILES,
        )
    }

    pub fn open_with_limits(
        path: impl AsRef<Path>,
        policy: ReflectionSyncPolicy,
        max_log_bytes: u64,
        max_rotated_files: usize,
    ) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let max_rotated = max_rotated_files.max(1);
        if max_log_bytes > 0 {
            if let Ok(meta) = std::fs::metadata(&path) {
                if meta.len() >= max_log_bytes {
                    force_rotate_files(&path, max_rotated)?;
                }
            }
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let written_bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
        Ok(Self {
            path,
            writer: Some(BufWriter::with_capacity(REFLECTION_BUF_CAPACITY, file)),
            policy,
            unflushed_records: 0,
            written_bytes,
            segment_user_bytes: written_bytes,
            max_log_bytes,
            max_rotated_files: max_rotated,
            last_segment_hash: None,
        })
    }

    pub fn policy(&self) -> ReflectionSyncPolicy {
        self.policy
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn written_bytes(&self) -> u64 {
        self.written_bytes
    }

    pub fn max_log_bytes(&self) -> u64 {
        self.max_log_bytes
    }

    pub fn last_segment_hash(&self) -> Option<&str> {
        self.last_segment_hash.as_deref()
    }

    pub fn write_audit_entry(&mut self, entry: &AuditEntry) -> std::io::Result<()> {
        let line = serde_json::to_string(entry)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        self.write_raw_line(&line)?;
        self.last_segment_hash = Some(entry.hash.clone());
        Ok(())
    }

    pub fn write_json_line<T: Serialize>(&mut self, value: &T) -> std::io::Result<()> {
        let line = serde_json::to_string(value)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        self.write_raw_line(&line)
    }

    pub fn rotate_now(&mut self) -> std::io::Result<()> {
        self.release_handle()?;
        force_rotate_files(&self.path, self.max_rotated_files)?;
        self.written_bytes = 0;
        self.segment_user_bytes = 0;
        let file = OpenOptions::new().create(true).append(true).open(&self.path)?;
        self.writer = Some(BufWriter::with_capacity(REFLECTION_BUF_CAPACITY, file));
        if let Some(ref prev_hash) = self.last_segment_hash {
            let link = serde_json::json!({
                "segment_continuation_prev_hash": prev_hash,
            })
            .to_string();
            let w = self.writer.as_mut().expect("writer reopened");
            w.write_all(link.as_bytes())?;
            w.write_all(b"\n")?;
            w.flush()?;
            self.written_bytes = self.written_bytes.saturating_add(link.len() as u64 + 1);
        }
        Ok(())
    }

    pub fn write_raw_line(&mut self, line: &str) -> std::io::Result<()> {
        let line_bytes = line.len() as u64 + 1;
        if self.max_log_bytes > 0
            && self.segment_user_bytes > 0
            && self.written_bytes.saturating_add(line_bytes) > self.max_log_bytes
        {
            self.rotate_now()?;
        }
        if self.writer.is_none() {
            let file = OpenOptions::new().create(true).append(true).open(&self.path)?;
            self.written_bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
            self.segment_user_bytes = self.written_bytes;
            self.writer = Some(BufWriter::with_capacity(REFLECTION_BUF_CAPACITY, file));
        }
        let w = self.writer.as_mut().expect("writer reopened");
        w.write_all(line.as_bytes())?;
        w.write_all(b"\n")?;
        self.written_bytes = self.written_bytes.saturating_add(line_bytes);
        self.segment_user_bytes = self.segment_user_bytes.saturating_add(line_bytes);
        self.unflushed_records += 1;

        match self.policy {
            ReflectionSyncPolicy::SyncAll => {
                w.flush()?;
                w.get_ref().sync_all()?;
                self.unflushed_records = 0;
            }
            ReflectionSyncPolicy::OsFlush => {
                w.flush()?;
                self.unflushed_records = 0;
            }
            ReflectionSyncPolicy::Batch => {
                if self.unflushed_records >= REFLECTION_BATCH_FLUSH_RECORDS {
                    w.flush()?;
                    self.unflushed_records = 0;
                }
            }
        }
        Ok(())
    }

    pub fn flush(&mut self) -> std::io::Result<()> {
        if let Some(w) = self.writer.as_mut() {
            w.flush()?;
            if self.policy == ReflectionSyncPolicy::SyncAll {
                w.get_ref().sync_all()?;
            }
            self.unflushed_records = 0;
        }
        Ok(())
    }

    /// Flushes pending bytes and closes the underlying OS file handle cleanly.
    pub fn release_handle(&mut self) -> std::io::Result<()> {
        self.flush()?;
        self.writer = None;
        Ok(())
    }
}

impl Drop for ReflectionLogWriter {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

/// RAII flush guard ensuring buffered reflection logs reach disk before scope exit or fast-exit.
pub struct ReflectionFlushGuard {
    writer: Arc<Mutex<ReflectionLogWriter>>,
}

impl ReflectionFlushGuard {
    pub fn open(path: impl AsRef<Path>, policy: ReflectionSyncPolicy) -> std::io::Result<Self> {
        Ok(Self {
            writer: Arc::new(Mutex::new(ReflectionLogWriter::open(path, policy)?)),
        })
    }

    pub fn from_writer(writer: Arc<Mutex<ReflectionLogWriter>>) -> Self {
        Self { writer }
    }

    pub fn write_entry(&self, entry: &AuditEntry) -> std::io::Result<()> {
        self.writer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .write_audit_entry(entry)
    }

    pub fn write_raw_line(&self, line: &str) -> std::io::Result<()> {
        self.writer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .write_raw_line(line)
    }

    pub fn flush_now(&self) -> std::io::Result<()> {
        self.writer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .flush()
    }
}

impl Drop for ReflectionFlushGuard {
    fn drop(&mut self) {
        let _ = self
            .writer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .flush();
    }
}

enum BgCmd {
    Line(String),
    Flush(std::sync::mpsc::Sender<std::io::Result<()>>),
}

/// Non-blocking std-thread reflection writer preserving `< 2 ms` and `16.666 ms` caller frame budgets.
pub struct BackgroundReflectionWriter {
    tx: Option<std::sync::mpsc::SyncSender<BgCmd>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl BackgroundReflectionWriter {
    pub fn spawn(
        path: impl AsRef<Path>,
        policy: ReflectionSyncPolicy,
        max_log_bytes: u64,
        max_rotated_files: usize,
    ) -> std::io::Result<Self> {
        let mut inner =
            ReflectionLogWriter::open_with_limits(path, policy, max_log_bytes, max_rotated_files)?;
        let (tx, rx) = std::sync::mpsc::sync_channel::<BgCmd>(1024);
        let handle = std::thread::Builder::new()
            .name("lv-reflection-rotator".to_string())
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        BgCmd::Line(line) => {
                            let _ = inner.write_raw_line(&line);
                        }
                        BgCmd::Flush(ack) => {
                            let _ = ack.send(inner.flush());
                        }
                    }
                }
                let _ = inner.flush();
            })
            .map_err(std::io::Error::other)?;
        Ok(Self {
            tx: Some(tx),
            handle: Some(handle),
        })
    }

    pub fn try_enqueue_line(&self, line: String) -> bool {
        self.tx
            .as_ref()
            .is_some_and(|tx| tx.try_send(BgCmd::Line(line)).is_ok())
    }

    pub fn flush_sync(&self) -> std::io::Result<()> {
        let Some(tx) = self.tx.as_ref() else {
            return Ok(());
        };
        let (ack_tx, ack_rx) = std::sync::mpsc::channel();
        tx.send(BgCmd::Flush(ack_tx))
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "worker stopped"))?;
        ack_rx
            .recv()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "flush ack lost"))?
    }
}

impl Drop for BackgroundReflectionWriter {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflection_log_rotates_on_size_cap_and_links_hash_chain() {
        let dir = std::env::temp_dir().join(format!("lv-audit-rotate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let log_path = dir.join("reflection.jsonl");

        let mut chain = AuditChain::default();
        let mut writer =
            ReflectionLogWriter::open_with_limits(&log_path, ReflectionSyncPolicy::OsFlush, 512, 3)
                .unwrap();
        for i in 0..8 {
            let e = chain.append(1_760_000_000 + i, "test", &format!("record-{i}-payload"), None).clone();
            writer.write_audit_entry(&e).unwrap();
        }
        writer.flush().unwrap();
        assert!(writer.written_bytes() <= 512);
        assert!(dir.join("reflection.jsonl.1").exists());
        assert!(!dir.join("reflection.jsonl.4").exists());
        let active_text = std::fs::read_to_string(&log_path).unwrap();
        assert!(active_text.contains("segment_continuation_prev_hash"));

        let bg_path = dir.join("bg_reflection.jsonl");
        let bg = BackgroundReflectionWriter::spawn(&bg_path, ReflectionSyncPolicy::OsFlush, 128, 2).unwrap();
        for i in 0..6 {
            assert!(bg.try_enqueue_line(format!("{{\"seq\":{i},\"pad\":\"abcdefghijklmno\"}}")));
        }
        bg.flush_sync().unwrap();
        drop(bg);
        assert!(dir.join("bg_reflection.jsonl.1").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
