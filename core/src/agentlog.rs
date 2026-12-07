//! The agent log: one JSON line per event. It never holds typed text, page content, images, URL paths or
//! queries, cookies or codes: `Entry` has no field for them.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Temporary default taken from the plan's proposal (question P8 is still open).
pub const KEEP_DAYS: u64 = 30;
/// A caller repeating refused commands must not fill the disk.
const KEEP: usize = 5000;
const TRIM_AT: usize = 6000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub time: u64,
    pub agent: String,
    /// Account label, not its id.
    pub account: String,
    pub tool: String,
    /// Origin only (scheme, host, port).
    pub domain: String,
    /// "mulai", "ok" or a reason code.
    pub result: String,
}

pub struct Log {
    path: PathBuf,
    lines: usize,
    /// The file ends in a cut-off line: the next entry must start on a line of its own.
    torn: bool,
}

fn read(path: &Path) -> std::io::Result<Vec<Entry>> {
    match std::fs::read(path) {
        // A line cut off by a crash is skipped, not fatal.
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).lines().filter_map(|l| serde_json::from_str(l).ok()).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
}

impl Log {
    /// Opens the log and drops entries older than `KEEP_DAYS`.
    pub fn open(path: &Path, now: u64) -> std::io::Result<Log> {
        let mut log = Log { path: path.to_path_buf(), lines: 0, torn: false };
        log.trim(now)?;
        log.torn = std::fs::read(path).is_ok_and(|bytes| bytes.last().is_some_and(|b| *b != b'\n'));
        Ok(log)
    }

    fn trim(&mut self, now: u64) -> std::io::Result<()> {
        let all = read(&self.path)?;
        let before = all.len();
        let oldest = now.saturating_sub(KEEP_DAYS * 86_400);
        let mut kept: Vec<Entry> = all.into_iter().filter(|e| e.time >= oldest).collect();
        kept.drain(..kept.len().saturating_sub(KEEP));
        self.lines = kept.len();
        if kept.len() != before {
            let tmp = self.path.with_extension("tmp");
            let mut text = String::new();
            for entry in &kept {
                text.push_str(&serde_json::to_string(entry)?);
                text.push('\n');
            }
            std::fs::write(&tmp, text)?;
            std::fs::rename(&tmp, &self.path)?;
            self.torn = false;
        }
        Ok(())
    }

    pub fn add(&mut self, entry: &Entry) -> std::io::Result<()> {
        if self.lines >= TRIM_AT {
            self.trim(entry.time)?;
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut line = if self.torn { vec![b'\n'] } else { vec![] };
        serde_json::to_writer(&mut line, entry)?;
        line.push(b'\n');
        // A write that fails halfway may leave a cut-off line behind.
        self.torn = true;
        std::fs::OpenOptions::new().create(true).append(true).open(&self.path)?.write_all(&line)?;
        self.torn = false;
        self.lines += 1;
        Ok(())
    }

    /// The newest entries first.
    pub fn recent(&self, count: usize) -> std::io::Result<Vec<Entry>> {
        Ok(read(&self.path)?.into_iter().rev().take(count).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(time: u64) -> Entry {
        Entry { time, agent: "a".into(), account: "A".into(), tool: "click".into(), domain: "https://a.com".into(), result: "ok".into() }
    }

    #[test]
    fn old_entries_and_floods_are_trimmed_and_a_broken_line_is_skipped() {
        let dir = std::env::temp_dir().join(format!("rj-core-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("agent-log.jsonl");
        let now = 100 * 86_400;
        let mut log = Log::open(&path, now).unwrap();
        log.add(&entry(now - 31 * 86_400)).unwrap();
        log.add(&entry(now - 29 * 86_400)).unwrap();
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"{ rusak\n").unwrap();
        let mut log = Log::open(&path, now).unwrap();
        assert_eq!(log.recent(10).unwrap(), [entry(now - 29 * 86_400)]);
        for _ in 0..TRIM_AT + 5 {
            log.add(&entry(now)).unwrap();
        }
        assert!(log.recent(usize::MAX).unwrap().len() <= TRIM_AT);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_entry_added_after_a_cut_off_line_is_still_read() {
        let dir = std::env::temp_dir().join(format!("rj-core-tornlog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("agent-log.jsonl");
        std::fs::write(&path, "{\"time\":1,\"ag").unwrap();
        let mut log = Log::open(&path, 5).unwrap();
        log.add(&entry(5)).unwrap();
        assert_eq!(log.recent(10).unwrap(), [entry(5)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unwritable_log_is_an_error() {
        let dir = std::env::temp_dir().join(format!("rj-core-nolog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("file"), "x").unwrap();
        let mut log = Log { path: dir.join("file").join("agent-log.jsonl"), lines: 0, torn: false };
        assert!(log.add(&entry(1)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
