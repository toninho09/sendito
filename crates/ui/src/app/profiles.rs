//! Loading execution profiles and the comparison with the previous run.

use super::*;

impl App {
    pub fn load_profiles(&mut self) {
        let path = sendito_store::profile::profile_path(&self.project.root);
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let list = tokio::task::spawn_blocking(move || {
                sendito_store::profile::load(&path).unwrap_or_default()
            })
            .await
            .unwrap_or_default();
            let _ = tx.send(AppMsg::Profiles(list));
        });
    }
}

/// The slow/fast notice against the previous run, using the same rule for
/// both sides: at least 1.5x and at least 50 ms apart.
pub(super) fn speed_note(previous_ms: Option<u64>, new_ms: u64) -> Option<(String, StatusKind)> {
    let prev = previous_ms?;
    if prev == 0 || new_ms == 0 {
        return None;
    }
    let (a, b) = (prev as f64, new_ms as f64);
    if b >= a * 1.5 && new_ms >= prev.saturating_add(50) {
        Some((
            format!(
                "slower than last run ({} vs {})",
                crate::tab::fmt_ms(b),
                crate::tab::fmt_ms(a)
            ),
            StatusKind::Warn,
        ))
    } else if a >= b * 1.5 && prev >= new_ms.saturating_add(50) {
        Some((
            format!(
                "faster than last run ({} vs {})",
                crate::tab::fmt_ms(b),
                crate::tab::fmt_ms(a)
            ),
            StatusKind::Info,
        ))
    } else {
        None
    }
}

/// The sparkline and summary added to the Timing tab for a profiled send.
pub(super) fn profile_text(
    before: &sendito_store::profile::ProfileSummary,
    new_ms: u64,
    note: Option<&str>,
) -> String {
    const BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let mut samples = before.samples.clone();
    samples.push(new_ms);
    if samples.len() > sendito_store::profile::SAMPLES {
        let drop = samples.len() - sendito_store::profile::SAMPLES;
        samples.drain(..drop);
    }
    let max = samples.iter().copied().max().unwrap_or(0) as f64;
    let marks: String = samples
        .iter()
        .map(|ms| {
            if max <= 0.0 {
                BLOCKS[0]
            } else {
                BLOCKS[(((*ms as f64 / max) * 7.0).clamp(0.0, 7.0)) as usize]
            }
        })
        .collect();
    let mut sorted = samples.clone();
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
    let fmt = |v: Option<u64>| {
        v.map(|n| crate::tab::fmt_ms(n as f64))
            .unwrap_or_else(|| "-".into())
    };
    let mut s = format!(
        "\nProfile\n\n  {marks}\n\n  {} runs · median {} · last {}\n",
        before.count + 1,
        fmt(median),
        crate::tab::fmt_ms(new_ms as f64)
    );
    if let Some(n) = note {
        s.push_str(&format!("  {n}\n"));
    }
    s
}
