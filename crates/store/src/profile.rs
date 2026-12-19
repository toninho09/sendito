//! Per-request execution profiles (timings and sizes), stored per collection.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Result, StoreError};

/// The largest profile file kept; the oldest complete lines are dropped.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Samples in one sparkline or median.
pub const SAMPLES: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileEntry {
    pub ts: String,
    pub fp: String,
    #[serde(default)]
    pub env: Option<String>,
    #[serde(default)]
    pub status: Option<u16>,
    pub duration_ms: u64,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProfileSummary {
    pub count: usize,
    pub last: Option<u64>,
    pub median: Option<u64>,
    pub samples: Vec<u64>,
}

impl ProfileEntry {
    pub fn new(
        fp: impl Into<String>,
        env: Option<String>,
        status: Option<u16>,
        duration_ms: u64,
        size: u64,
    ) -> Self {
        Self {
            ts: crate::history::now_rfc3339(),
            fp: fp.into(),
            env,
            status,
            duration_ms,
            size,
        }
    }
}

pub fn profile_path(root: &Path) -> std::path::PathBuf {
    root.join(".sendito").join("profiles.jsonl")
}

pub fn append(path: &Path, entry: &ProfileEntry) -> Result<()> {
    let line = serde_json::to_string(entry).map_err(|e| StoreError::Invalid(e.to_string()))?;
    crate::fsio::append_jsonl(path, &line, MAX_BYTES)
}

pub fn load(path: &Path) -> Result<Vec<ProfileEntry>> {
    let f = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(StoreError::io(path, e)),
    };
    use std::io::BufRead;
    let mut out = Vec::new();
    for line in std::io::BufReader::new(f).split(b'\n') {
        let Ok(line) = line else { break };
        if line.is_empty() {
            continue;
        }
        if let Ok(e) = serde_json::from_slice::<ProfileEntry>(&line) {
            out.push(e);
        }
    }
    Ok(out)
}

/// Summary of the entries that share `fp` and `env`.
pub fn summary(entries: &[ProfileEntry], fp: &str, env: Option<&str>) -> ProfileSummary {
    let matching: Vec<&ProfileEntry> = entries
        .iter()
        .filter(|e| e.fp == fp && e.env.as_deref() == env)
        .collect();
    let durations: Vec<u64> = matching.iter().map(|e| e.duration_ms).collect();
    let tail = if durations.len() > SAMPLES {
        &durations[durations.len() - SAMPLES..]
    } else {
        &durations[..]
    };
    let mut sorted = tail.to_vec();
    sorted.sort_unstable();
    let median = if sorted.is_empty() {
        None
    } else if sorted.len() % 2 == 1 {
        Some(sorted[sorted.len() / 2])
    } else {
        let a = sorted[sorted.len() / 2 - 1];
        let b = sorted[sorted.len() / 2];
        Some(a.saturating_add(b) / 2)
    };
    ProfileSummary {
        count: matching.len(),
        last: durations.last().copied(),
        median,
        samples: tail.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_load_trim_and_median() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.jsonl");
        for i in 0..5 {
            append(
                &path,
                &ProfileEntry::new("abc", Some("local".into()), Some(200), (i + 1) * 100, 10),
            )
            .unwrap();
        }
        let entries = load(&path).unwrap();
        assert_eq!(entries.len(), 5);
        let s = summary(&entries, "abc", Some("local"));
        assert_eq!(s.count, 5);
        assert_eq!(s.last, Some(500));
        assert_eq!(s.median, Some(300));
        assert_eq!(s.samples, vec![100, 200, 300, 400, 500]);
        // Another env or fingerprint is ignored.
        assert_eq!(summary(&entries, "abc", Some("prod")).count, 0);
    }

    #[test]
    fn corrupt_lines_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.jsonl");
        std::fs::write(
            &path,
            "not json\n{\"ts\":\"x\",\"fp\":\"a\",\"duration_ms\":1,\"size\":0}\n",
        )
        .unwrap();
        assert_eq!(load(&path).unwrap().len(), 1);
    }
}
