//! History panel: load, open and save an entry.

use super::*;

fn history_search_text(entry: &HistoryEntry) -> String {
    let status = entry
        .status
        .map(|s| s.to_string())
        .unwrap_or_else(|| "error".into());
    format!(
        "{} {status} {} {} {}",
        entry.badge,
        entry.name,
        entry.target,
        entry.env.as_deref().unwrap_or_default()
    )
}

/// The first position of `matches` that shows entry `end` within `height`
/// rows without leaving empty rows above it.
pub(crate) fn history_window_start(
    h: &[HistoryEntry],
    matches: &[usize],
    end: usize,
    height: usize,
) -> usize {
    if end >= matches.len() || height == 0 {
        return end;
    }
    let day = |pos: usize| h[matches[pos]].ts.get(0..10);
    let mut start = end;
    let mut len = 1usize;
    let mut runs = 1usize;
    let mut next_day = day(end);
    let mut p = end;
    while p > 0 {
        let d = day(p - 1);
        let new_len = len + 1;
        let new_runs = runs + usize::from(d != next_day);
        if 2 * new_len + new_runs > height {
            break;
        }
        start = p - 1;
        len = new_len;
        runs = new_runs;
        next_day = d;
        p -= 1;
    }
    start
}

impl App {
    // ----- history ------------------------------------------------------

    pub(super) fn toggle_history(&mut self) {
        if self.sidebar_mode == SidebarMode::History && matches!(self.focus, Focus::Sidebar) {
            self.sidebar_mode = SidebarMode::Tree;
            return;
        }
        self.sidebar_mode = SidebarMode::History;
        self.layout.sidebar_visible = true;
        self.focus = Focus::Sidebar;
        self.load_history();
    }

    pub fn load_history(&mut self) {
        let path = sendito_store::history::history_path(&self.project.root);
        let max = self.project.config.history.max_entries.max(1);
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let h = tokio::task::spawn_blocking(move || {
                sendito_store::history::load(&path, max).unwrap_or_default()
            })
            .await
            .unwrap_or_default();
            let _ = tx.send(AppMsg::History(h));
        });
    }

    pub(crate) fn history_matches(&self) -> Vec<usize> {
        let query = self.history_filter.text().to_lowercase();
        let Some(h) = &self.history else {
            return Vec::new();
        };
        if query.is_empty() {
            return (0..h.len()).collect();
        }
        h.iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                history_search_text(entry)
                    .to_lowercase()
                    .contains(&query)
                    .then_some(i)
            })
            .collect()
    }

    pub(super) fn reset_history_selection(&mut self) {
        let rows = self.history_matches();
        if !rows.contains(&self.history_sel) {
            self.history_sel = rows.first().copied().unwrap_or(0);
        }
        self.history_follow = true;
    }

    pub(super) fn history_max_scroll(&self) -> usize {
        let Some(h) = &self.history else {
            return 0;
        };
        let matches = self.history_matches();
        if matches.is_empty() {
            return 0;
        }
        history_window_start(
            h,
            &matches,
            matches.len() - 1,
            self.areas.tree.height as usize,
        )
    }

    pub(super) fn history_palette_rows(&self) -> Vec<(PaletteItem, String, String)> {
        self.history
            .iter()
            .flatten()
            .enumerate()
            .map(|(index, entry)| {
                let status = entry
                    .status
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "error".into());
                (
                    PaletteItem::History {
                        index,
                        ts: entry.ts.clone(),
                        target: entry.target.clone(),
                    },
                    format!("History: {} {status} {}", entry.badge, entry.name),
                    format!(
                        "{} {}",
                        entry.env.as_deref().unwrap_or_default(),
                        entry.target
                    ),
                )
            })
            .collect()
    }

    pub(super) fn open_history_entry(&mut self, index: usize, ts: &str, target: &str) {
        let exact = self
            .history
            .as_deref()
            .and_then(|h| h.get(index))
            .is_some_and(|e| e.ts == ts && e.target == target);
        let found = if exact {
            Some(index)
        } else {
            self.history
                .iter()
                .flatten()
                .position(|e| e.ts == ts && e.target == target)
        };
        if let Some(i) = found {
            self.open_history(i, false);
        } else {
            self.set_status(
                "This history entry is no longer available.",
                StatusKind::Info,
            );
        }
    }

    pub(super) fn open_history(&mut self, i: usize, resend: bool) {
        let Some(e) = self.history.as_ref().and_then(|h| h.get(i)).cloned() else {
            return;
        };
        match sendito_store::request_file::parse(&e.request) {
            Ok(req) => {
                self.new_tab(req);
                if let Some(t) = self.tab_mut() {
                    t.name = e.name.clone();
                    let when = e.ts.get(11..19).unwrap_or(&e.ts);
                    t.origin = Some(format!("from history ({when})"));
                    t.origin_path = e.path.clone();
                    // Unchanged from the history entry: not an unsaved edit.
                    t.set_saved(Some(t.model.clone()));
                }
                if !resend {
                    self.show_history_response(&e);
                }
                if resend {
                    self.status = None;
                    self.send(false);
                    if self.status.is_none() {
                        let when = e.ts.get(11..19).unwrap_or(&e.ts);
                        self.set_status(
                            format!("resent the history entry of {when} ({})", e.name),
                            StatusKind::Info,
                        );
                    }
                }
            }
            Err(err) => self.set_status(
                format!("cannot read history entry: {err}"),
                StatusKind::Error,
            ),
        }
    }

    /// Shows the response kept with a history entry in the active tab.
    fn show_history_response(&mut self, e: &HistoryEntry) {
        let Some(id) = &e.response else { return };
        let path = sendito_store::history::history_path(&self.project.root);
        match sendito_store::history::load_response(&path, id) {
            Ok(ex) => {
                let when = e.ts.get(11..19).unwrap_or(&e.ts);
                let label = if e.size > ex.body.len() as u64 {
                    format!("{when} · body cut")
                } else {
                    when.to_string()
                };
                let resp = Response::from_stored(ex, crate::tab::Stored::History(label));
                if let Some(t) = self.tab_mut() {
                    t.response = Some(resp);
                    t.resp_tab = 0;
                }
            }
            Err(err) => self.set_status(
                format!("the response of this history entry did not load: {err}"),
                StatusKind::Warn,
            ),
        }
    }

    pub(super) fn save_history_prompt(&mut self, i: usize) {
        let Some(e) = self.history.as_ref().and_then(|h| h.get(i)).cloned() else {
            return;
        };
        let folders = self.tree.all_folders();
        let labels: Vec<String> = folders
            .iter()
            .map(|f| {
                if f.is_empty() {
                    "/ (collection root)".into()
                } else {
                    format!("/{f}")
                }
            })
            .collect();
        // The entry's own folder, else the folder selected in the tree (as for
        // new requests and folders).
        let target = self.tree.target_folder();
        let idx = e
            .path
            .as_deref()
            .map(parent_rel)
            .and_then(|p| folders.iter().position(|f| f == p))
            .or_else(|| folders.iter().position(|f| *f == target))
            .unwrap_or(0);
        // The original request usually still exists: offer a free name, and
        // say why it differs.
        let folder = folders.get(idx).cloned().unwrap_or_default();
        let exists = |n: &str| {
            self.project
                .root
                .join(sendito_store::collection::join_rel(
                    &folder,
                    &format!("{n}.toml"),
                ))
                .exists()
        };
        let mut name = e.name.clone();
        let mut note = None;
        if exists(&name) {
            let mut k = 2;
            while exists(&format!("{} {k}", e.name)) {
                k += 1;
            }
            name = format!("{} {k}", e.name);
            // No-break spaces keep each name on one line when the note wraps.
            let nb = |t: &str| t.replace(' ', "\u{a0}");
            note = Some(format!(
                "\"{}\" exists in /{}; suggested name \"{}\" is selected: typing replaces it.",
                nb(&e.name),
                nb(&folder),
                nb(&name)
            ));
        }
        let mut input = TextEditor::single(&name);
        input.move_to_end();
        if note.is_some() {
            // A suggested name: selected, so typing replaces it.
            input.select_all();
        }
        let mut prompt = Prompt::new(
            "Save request (from history)",
            "Name",
            input,
            vec![("In folder".into(), labels, idx)],
            PromptAction::SaveHistory(Box::new(e)),
        );
        prompt.note = note;
        self.overlay = Some(Overlay::Prompt(prompt));
    }
}
