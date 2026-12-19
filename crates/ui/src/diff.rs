//! Comparing two responses as a unified text diff.

use crate::tab::Response;
use crate::viewer::{Doc, Syntax, ViewMode, Viewer};

/// A response reduced to the parts a diff reads.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub label: String,
    pub status: Option<u16>,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub content_type: Option<String>,
    pub time_ms: Option<f64>,
    pub size: Option<u64>,
    pub truncated: bool,
}

/// The largest previous body kept in memory for comparison.
const MAX_PREVIOUS_BODY: usize = 8 * 1024 * 1024;
/// Above this line count or byte size, the diff shows the summary only.
const MAX_DIFF_LINES: usize = 50_000;
const MAX_DIFF_BYTES: usize = 4 * 1024 * 1024;
/// The LCS table is skipped above this many cells.
const MAX_LCS_CELLS: usize = 4_000_000;

impl Snapshot {
    pub fn from_response(r: &Response) -> Option<Self> {
        Self::from_response_label(r, "current response")
    }

    /// The snapshot of the response before the current one.
    pub fn from_previous(r: &Response) -> Option<Self> {
        Self::from_response_label(r, "previous response")
    }

    /// The comparable previous response, if there is one.
    pub fn from_previous_response(r: Option<&Response>) -> Option<Self> {
        r.filter(|r| {
            !r.summary.status.is_empty()
                || r.summary.code.is_some()
                || r.summary.error.is_some()
                || r.stored.is_some()
        })
        .and_then(Self::from_previous)
    }

    fn from_response_label(r: &Response, default_label: &str) -> Option<Self> {
        let body = r
            .jq_src
            .clone()
            .unwrap_or_else(|| r.body.doc.bytes().to_vec());
        if body.len() > MAX_PREVIOUS_BODY {
            return None;
        }
        let (status, reason, headers) = match &r.http_head {
            Some(h) => (Some(h.status), h.reason.clone(), h.headers.clone()),
            None => (r.summary.code, r.summary.status.clone(), Vec::new()),
        };
        let content_type = headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.clone());
        let size = r.summary.size.or(Some(body.len() as u64));
        Some(Self {
            label: r
                .stored
                .as_ref()
                .map(|s| s.label())
                .unwrap_or_else(|| default_label.into()),
            status,
            reason,
            headers,
            body,
            content_type,
            time_ms: r.summary.time_ms,
            size,
            truncated: false,
        })
    }

    pub fn from_example(ex: &sendito_store::examples::Example, label: impl Into<String>) -> Self {
        let content_type = ex
            .headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.clone());
        Self {
            label: label.into(),
            status: Some(ex.status),
            reason: ex.reason.clone(),
            headers: ex.headers.clone(),
            size: Some(ex.body.len() as u64),
            body: ex.body.clone(),
            content_type,
            time_ms: None,
            truncated: false,
        }
    }

    pub fn from_history(
        entry: &sendito_store::history::HistoryEntry,
        ex: &sendito_store::examples::Example,
    ) -> Self {
        let when = entry.ts.get(11..19).unwrap_or(&entry.ts);
        let mut s = Self::from_example(ex, format!("history {when}"));
        s.time_ms = Some(entry.duration_ms as f64);
        s.size = Some(entry.size);
        s.truncated = entry.size > ex.body.len() as u64;
        s
    }
}

/// The viewer of the response Diff tab.
#[derive(Debug, Clone)]
pub struct DiffView {
    pub viewer: Viewer,
    pub ready: bool,
}

impl Default for DiffView {
    fn default() -> Self {
        let mut viewer = Viewer::new(Doc::text(
            "No diff yet. Press :diff or Ctrl+W D to compare.",
        ));
        viewer.wrap = true;
        viewer.syntax = Syntax::Diff;
        Self {
            viewer,
            ready: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Same,
    Add,
    Del,
}

/// Differences from `old` to `new`, shown as the Diff tab.
pub fn compute(old: &Snapshot, new: &Snapshot) -> DiffView {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("--- {}", old.label));
    lines.push(format!("+++ {}", new.label));
    if status_text(old) != status_text(new) {
        lines.push(format!(
            "~ status: {} -> {}",
            status_text(old),
            status_text(new)
        ));
    } else {
        lines.push(format!("~ status: {} (unchanged)", status_text(old)));
    }
    if let (Some(a), Some(b)) = (old.time_ms, new.time_ms) {
        let d = b - a;
        if d.abs() >= 1.0 {
            lines.push(format!(
                "~ time: {:.0} ms -> {:.0} ms ({}{:.0} ms)",
                a,
                b,
                if d >= 0.0 { "+" } else { "" },
                d
            ));
        }
    }
    if old.size != new.size {
        lines.push(format!(
            "~ size: {} -> {}",
            old.size
                .map(sendito_pipeline::human_size)
                .unwrap_or_else(|| "-".into()),
            new.size
                .map(sendito_pipeline::human_size)
                .unwrap_or_else(|| "-".into())
        ));
    }
    let header_lines = diff_headers(&old.headers, &new.headers);
    if header_lines.is_empty() {
        lines.push("~ headers: equal".into());
    } else {
        lines.push("~ headers:".into());
        lines.extend(header_lines);
    }
    if old.truncated || new.truncated {
        lines.push("~ note: a saved body is shorter than the original response (cut)".into());
    }
    lines.push("~ body:".into());
    let da = Doc::from_bytes(old.body.clone(), old.content_type.as_deref());
    let db = Doc::from_bytes(new.body.clone(), new.content_type.as_deref());
    if old.body == new.body {
        lines.push("  body is equal".into());
    } else if !da.valid_utf8 || !db.valid_utf8 {
        lines.push(format!(
            "  binary bodies differ ({} -> {} bytes)",
            old.body.len(),
            new.body.len()
        ));
    } else {
        let a = doc_lines(&da);
        let b = doc_lines(&db);
        if a.len() > MAX_DIFF_LINES
            || b.len() > MAX_DIFF_LINES
            || old.body.len() + new.body.len() > MAX_DIFF_BYTES
        {
            lines.push(format!(
                "  body too large to compare line by line ({} -> {} lines)",
                a.len(),
                b.len()
            ));
        } else {
            let ops = line_ops(&a, &b);
            push_ops(&ops, &a, &b, &mut lines);
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    let mut viewer = Viewer::new(Doc::text(&text));
    viewer.wrap = true;
    viewer.syntax = Syntax::Diff;
    DiffView {
        viewer,
        ready: true,
    }
}

fn status_text(s: &Snapshot) -> String {
    match s.status {
        Some(code) if !s.reason.is_empty() => format!("{code} {}", s.reason),
        Some(code) => code.to_string(),
        None => "no status".into(),
    }
}

fn diff_headers(old: &[(String, String)], new: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    let find = |list: &[(String, String)], name: &str| {
        list.iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    for (name, value) in new {
        match find(old, name) {
            None => out.push(format!("+ {name}: {value}")),
            Some(v) if v != *value => out.push(format!("~ {name}: {v} -> {value}")),
            _ => {}
        }
    }
    for (name, value) in old {
        if find(new, name).is_none() {
            out.push(format!("- {name}: {value}"));
        }
    }
    out
}

fn doc_lines(doc: &Doc) -> Vec<String> {
    let n = doc.line_count(ViewMode::Pretty);
    (0..n).map(|i| doc.line(ViewMode::Pretty, i)).collect()
}

fn line_ops(a: &[String], b: &[String]) -> Vec<(Op, usize, usize)> {
    // A common prefix and suffix keep the LCS table small.
    let mut start = 0usize;
    while start < a.len() && start < b.len() && a[start] == b[start] {
        start += 1;
    }
    let mut end_a = a.len();
    let mut end_b = b.len();
    while end_a > start && end_b > start && a[end_a - 1] == b[end_b - 1] {
        end_a -= 1;
        end_b -= 1;
    }
    let mut out = Vec::new();
    for i in 0..start {
        out.push((Op::Same, i, i));
    }
    let mid_a = &a[start..end_a];
    let mid_b = &b[start..end_b];
    if mid_a.len().saturating_mul(mid_b.len()) <= MAX_LCS_CELLS {
        lcs_ops(mid_a, mid_b, start, start, &mut out);
    } else {
        for (i, _) in mid_a.iter().enumerate() {
            out.push((Op::Del, start + i, start));
        }
        for (j, _) in mid_b.iter().enumerate() {
            out.push((Op::Add, end_a, start + j));
        }
    }
    for k in 0..(a.len() - end_a) {
        out.push((Op::Same, end_a + k, end_b + k));
    }
    out
}

fn lcs_ops(
    a: &[String],
    b: &[String],
    off_a: usize,
    off_b: usize,
    out: &mut Vec<(Op, usize, usize)>,
) {
    let (n, m) = (a.len(), b.len());
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push((Op::Same, off_a + i, off_b + j));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push((Op::Del, off_a + i, off_b + j));
            i += 1;
        } else {
            out.push((Op::Add, off_a + i, off_b + j));
            j += 1;
        }
    }
    while i < n {
        out.push((Op::Del, off_a + i, off_b + j));
        i += 1;
    }
    while j < m {
        out.push((Op::Add, off_a + i, off_b + j));
        j += 1;
    }
}

fn push_ops(ops: &[(Op, usize, usize)], a: &[String], b: &[String], lines: &mut Vec<String>) {
    // Fold long runs of equal lines, keeping 3 at each end.
    let mut i = 0usize;
    while i < ops.len() {
        if ops[i].0 != Op::Same {
            let (op, ia, ib) = ops[i];
            let text = match op {
                Op::Add => &b[ib],
                Op::Del => &a[ia],
                Op::Same => unreachable!(),
            };
            lines.push(format!(
                "{} {}",
                if op == Op::Add { '+' } else { '-' },
                text
            ));
            i += 1;
            continue;
        }
        let start = i;
        while i < ops.len() && ops[i].0 == Op::Same {
            i += 1;
        }
        let run = &ops[start..i];
        if run.len() > 6 {
            for (_, ia, _) in &run[..3] {
                lines.push(format!("  {}", a[*ia]));
            }
            lines.push(format!("  … {} unchanged lines …", run.len() - 6));
            for (_, ia, _) in &run[run.len() - 3..] {
                lines.push(format!("  {}", a[*ia]));
            }
        } else {
            for (_, ia, _) in run {
                lines.push(format!("  {}", a[*ia]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(body: &str, status: u16, headers: Vec<(&str, &str)>) -> Snapshot {
        Snapshot {
            label: "x".into(),
            status: Some(status),
            reason: "OK".into(),
            headers: headers
                .into_iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
            body: body.as_bytes().to_vec(),
            content_type: Some("application/json".into()),
            time_ms: None,
            size: Some(body.len() as u64),
            truncated: false,
        }
    }

    #[test]
    fn json_diff_marks_added_and_removed() {
        let a = snap(r#"{"a":1,"b":2}"#, 200, vec![]);
        let b = snap(r#"{"a":1,"c":3}"#, 200, vec![]);
        let d = compute(&a, &b);
        let text: String = (0..d.viewer.doc.line_count(ViewMode::Raw))
            .map(|i| d.viewer.doc.line(ViewMode::Raw, i))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(d.ready);
        assert!(text.contains("- "), "{text}");
        assert!(text.contains("+ "), "{text}");
    }

    #[test]
    fn headers_and_status_changes_appear() {
        let a = snap("{\"a\":1}", 200, vec![("X-A", "1")]);
        let b = snap("{\"a\":1}", 404, vec![("X-B", "2")]);
        let d = compute(&a, &b);
        let text = d.viewer.doc.line(ViewMode::Raw, 0);
        let _ = text;
        let full: String = (0..d.viewer.doc.line_count(ViewMode::Raw))
            .map(|i| d.viewer.doc.line(ViewMode::Raw, i))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(full.contains("200"), "{full}");
        assert!(full.contains("404"), "{full}");
        assert!(full.contains("- X-A: 1"), "{full}");
        assert!(full.contains("+ X-B: 2"), "{full}");
    }

    #[test]
    fn a_cut_saved_body_is_reported() {
        let a = snap("{\"a\":1}", 200, vec![]);
        let mut b = snap("{\"a\":2}", 200, vec![]);
        b.truncated = true;
        let d = compute(&a, &b);
        let full: String = (0..d.viewer.doc.line_count(ViewMode::Raw))
            .map(|i| d.viewer.doc.line(ViewMode::Raw, i))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            full.contains("shorter than the original response"),
            "{full}"
        );
    }

    #[test]
    fn binary_bodies_are_reported_without_lines() {
        let mut a = snap("", 200, vec![]);
        let mut b = snap("", 200, vec![]);
        a.body = vec![0xff, 1, 2];
        b.body = vec![0xff, 3, 4];
        let d = compute(&a, &b);
        let full: String = (0..d.viewer.doc.line_count(ViewMode::Raw))
            .map(|i| d.viewer.doc.line(ViewMode::Raw, i))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(full.contains("binary bodies differ"), "{full}");
    }
}
