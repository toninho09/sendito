//! Audit log of sends on a production environment.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;

/// The largest audit file kept; the oldest complete lines are dropped.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub ts: String,
    pub env: Option<String>,
    pub source: String,
    pub name: String,
    pub path: Option<String>,
    pub badge: String,
    pub target: String,
    pub status: Option<i64>,
    pub duration_ms: u64,
    pub size: u64,
    #[serde(default)]
    pub error: Option<String>,
}

pub fn audit_path(root: &Path) -> PathBuf {
    root.join(".sendito").join("audit.jsonl")
}

pub fn append(path: &Path, entry: &AuditEntry) -> Result<()> {
    let line =
        serde_json::to_string(entry).map_err(|e| crate::StoreError::Invalid(e.to_string()))?;
    crate::fsio::append_jsonl(path, &line, MAX_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(target: &str) -> AuditEntry {
        AuditEntry {
            ts: "2026-01-01T00:00:00Z".into(),
            env: Some("prod".into()),
            source: "run".into(),
            name: "create".into(),
            path: Some("Users/create.toml".into()),
            badge: "POST".into(),
            target: target.into(),
            status: Some(201),
            duration_ms: 12,
            size: 10,
            error: None,
        }
    }

    #[test]
    fn appends_private_jsonl() {
        let dir = tempfile::tempdir().unwrap();
        let path = audit_path(dir.path());
        append(&path, &entry("https://example.com/users")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"badge\":\"POST\""));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }
}
