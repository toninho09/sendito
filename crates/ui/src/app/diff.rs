//! Comparing the current response with another response.

use super::*;
use crate::diff::{Snapshot, compute};

impl App {
    /// `:diff [previous|example|history]` and the compare key.
    pub(super) fn diff_command(&mut self, arg: &str) {
        let arg = arg.trim();
        if self.tab().and_then(|t| t.response.as_ref()).is_none() {
            return self.set_status(
                "send the request first: no response to compare",
                StatusKind::Warn,
            );
        }
        match arg {
            "" => self.open_diff_source_picker(),
            "previous" => self.diff_previous(),
            "example" => self.open_diff_example_picker(),
            "history" => self.open_diff_history_picker(),
            _ => self.set_status("usage: :diff [previous|example|history]", StatusKind::Error),
        }
    }

    fn current_snapshot(&self) -> Result<Snapshot, String> {
        self.tab()
            .and_then(|t| t.response.as_ref())
            .and_then(Snapshot::from_response)
            .ok_or_else(|| "no current response, or it is too large to compare".to_string())
    }

    fn apply_diff(&mut self, source: Snapshot) {
        let current = match self.current_snapshot() {
            Ok(c) => c,
            Err(e) => return self.set_status(e, StatusKind::Warn),
        };
        let diff = compute(&source, &current);
        let Some(t) = self.tab_mut() else { return };
        let Some(resp) = t.response.as_mut() else {
            return;
        };
        resp.diff = diff;
        t.resp_tab = 4;
        self.focus = Focus::RespBody;
        self.set_status(
            format!("diff: {} -> current response", source.label),
            StatusKind::Info,
        );
    }

    fn diff_previous(&mut self) {
        let prev = self.tab().and_then(|t| t.previous.clone());
        match prev {
            Some(s) => self.apply_diff(s),
            None => self.set_status(
                "no previous response in this tab yet (send it twice, or compare with an example or history)",
                StatusKind::Warn,
            ),
        }
    }

    fn open_diff_source_picker(&mut self) {
        let items = vec![
            "Previous response".to_string(),
            "Saved example…".to_string(),
            "History entry…".to_string(),
        ];
        let details = vec![
            "the response before the current one".to_string(),
            "an example of this request".to_string(),
            "a response saved in the history".to_string(),
        ];
        self.overlay = Some(Overlay::Picker(Picker::new(
            "Compare response with",
            items,
            details,
            PickAction::DiffSource,
            Some(0),
        )));
    }

    pub(super) fn diff_source_pick(&mut self, index: usize) {
        match index {
            0 => self.diff_previous(),
            1 => self.open_diff_example_picker(),
            2 => self.open_diff_history_picker(),
            _ => {}
        }
    }

    fn open_diff_example_picker(&mut self) {
        let rel = match self.example_request() {
            Ok(r) => r,
            Err(e) => return self.set_status(e, StatusKind::Warn),
        };
        let names = match sendito_store::examples::list(&self.project.coll, &rel) {
            Ok(n) => n,
            Err(e) => return self.set_status(e.to_string(), StatusKind::Error),
        };
        if names.is_empty() {
            return self.set_status(
                "no saved examples: send the request, then :saveexample",
                StatusKind::Info,
            );
        }
        let details = names
            .iter()
            .map(|n| {
                sendito_store::examples::load(&self.project.coll, &rel, n)
                    .map(|e| format!("{} {}", e.status, e.reason))
                    .unwrap_or_else(|e| e.to_string())
            })
            .collect();
        self.overlay = Some(Overlay::Picker(Picker::new(
            "Compare with a saved example",
            names,
            details,
            PickAction::DiffExample,
            None,
        )));
    }

    pub(super) fn diff_example(&mut self, name: &str) {
        let rel = match self.example_request() {
            Ok(r) => r,
            Err(e) => return self.set_status(e, StatusKind::Warn),
        };
        match sendito_store::examples::load(&self.project.coll, &rel, name) {
            Ok(ex) => {
                let label = format!("example {name}");
                self.apply_diff(Snapshot::from_example(&ex, label));
            }
            Err(e) => self.set_status(e.to_string(), StatusKind::Error),
        }
    }

    fn history_with_response(&self) -> Vec<(usize, HistoryEntry)> {
        self.history
            .iter()
            .flatten()
            .enumerate()
            .filter(|(_, e)| e.response.is_some())
            .map(|(i, e)| (i, e.clone()))
            .collect()
    }

    fn open_diff_history_picker(&mut self) {
        if self.history.is_none() {
            self.load_history();
        }
        let entries = self.history_with_response();
        if entries.is_empty() {
            return self.set_status(
                "no history responses to compare (History needs saved responses)",
                StatusKind::Info,
            );
        }
        let items: Vec<String> = entries
            .iter()
            .map(|(_, e)| {
                let when = e.ts.get(11..19).unwrap_or(&e.ts);
                format!(
                    "{when} {} {} {}",
                    e.badge,
                    e.name,
                    e.status.map_or("error".into(), |s| s.to_string())
                )
            })
            .collect();
        let details: Vec<String> = entries
            .iter()
            .map(|(_, e)| e.env.clone().unwrap_or_else(|| "(no environment)".into()))
            .collect();
        let keys: Vec<(usize, String, String)> = entries
            .iter()
            .map(|(i, e)| (*i, e.ts.clone(), e.target.clone()))
            .collect();
        self.overlay = Some(Overlay::Picker(Picker::new(
            "Compare with a history entry",
            items,
            details,
            PickAction::DiffHistory { entries: keys },
            Some(0),
        )));
    }

    pub(super) fn diff_history_pick(&mut self, index: usize, ts: &str, target: &str) {
        let entry = self.find_history_response(index, ts, target);
        let Some(e) = entry else {
            return self.set_status(
                "This history entry is no longer available.",
                StatusKind::Info,
            );
        };
        let Some(id) = &e.response else {
            return self.set_status("this history entry has no saved response", StatusKind::Warn);
        };
        let path = sendito_store::history::history_path(&self.project.root);
        match sendito_store::history::load_response(&path, id) {
            Ok(ex) => self.apply_diff(Snapshot::from_history(&e, &ex)),
            Err(err) => self.set_status(
                format!("the response of this history entry did not load: {err}"),
                StatusKind::Error,
            ),
        }
    }

    fn find_history_response(&self, index: usize, ts: &str, target: &str) -> Option<HistoryEntry> {
        let h = self.history.as_ref()?;
        if let Some(e) = h.get(index)
            && e.ts == ts
            && e.target == target
            && e.response.is_some()
        {
            return Some(e.clone());
        }
        h.iter()
            .find(|e| e.ts == ts && e.target == target && e.response.is_some())
            .cloned()
    }
}
