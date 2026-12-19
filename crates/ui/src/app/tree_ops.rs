//! Collection tree operations: open, new, rename, duplicate, delete and move.

use super::*;
use crate::tree::repath;

impl App {
    // ----- tree operations ----------------------------------------------

    pub(super) fn tree_open(&mut self) {
        let Some(row) = self.tree.selected_row().cloned() else {
            return;
        };
        match row.kind {
            RowKind::Folder { .. } => {
                if self.tree.filter.is_empty() {
                    self.tree.toggle(&row.rel);
                    self.session_dirty = true;
                }
            }
            RowKind::Request { .. } => self.open_request(&row.rel),
            RowKind::Section => {}
        }
    }

    /// Folder choice row: all folders, the tree's target folder selected.
    pub(super) fn folder_choice(&self) -> (String, Vec<String>, usize) {
        let folders = self.tree.all_folders();
        let target = self.tree.target_folder();
        let idx = folders.iter().position(|f| *f == target).unwrap_or(0);
        let labels = folders
            .iter()
            .map(|f| {
                if f.is_empty() {
                    "/ (collection root)".to_string()
                } else {
                    format!("/{f}")
                }
            })
            .collect();
        ("In folder".into(), labels, idx)
    }

    pub(super) fn prompt_new_request(&mut self) {
        let folder = self.tree.target_folder();
        self.overlay = Some(Overlay::Prompt(Prompt::new(
            "New request",
            "Name",
            TextEditor::single(""),
            vec![
                (
                    "Type".into(),
                    vec![
                        "HTTP".into(),
                        "gRPC".into(),
                        "WebSocket".into(),
                        "MCP".into(),
                        "SSE".into(),
                        "MQTT".into(),
                    ],
                    0,
                ),
                self.folder_choice(),
            ],
            PromptAction::NewRequest { folder },
        )));
    }

    pub(super) fn prompt_new_folder(&mut self) {
        let folder = self.tree.target_folder();
        self.overlay = Some(Overlay::Prompt(Prompt::new(
            "New folder",
            "Name",
            TextEditor::single(""),
            vec![self.folder_choice()],
            PromptAction::NewFolder { folder },
        )));
    }

    pub(super) fn prompt_rename(&mut self) {
        let Some(row) = self.tree.selected_row().cloned() else {
            return;
        };
        let mut input = TextEditor::single(&row.name);
        input.select_all();
        self.overlay = Some(Overlay::Prompt(Prompt::new(
            &format!(
                "Rename {}",
                if row.is_folder() { "folder" } else { "request" }
            ),
            "New name",
            input,
            vec![],
            PromptAction::Rename(row.rel),
        )));
    }

    pub(super) fn tree_toggle_mark(&mut self) {
        let Some(row) = self.tree.selected_row().cloned() else {
            return;
        };
        if row.is_section() {
            return;
        }
        let on = self.tree.toggle_mark(&row.rel);
        let n = self.tree.marked.len();
        self.set_status(
            if on {
                format!("marked {} · {n} marked", row.name)
            } else {
                format!("unmarked {} · {n} marked", row.name)
            },
            StatusKind::Info,
        );
    }

    pub(super) fn tree_duplicate(&mut self) {
        let rels = self.tree.pruned_marks();
        if !rels.is_empty() {
            let mut ok = 0usize;
            let mut errors = Vec::new();
            for rel in &rels {
                match self.project.coll.duplicate(rel) {
                    Ok(_) => ok += 1,
                    Err(e) => errors.push(format!("{rel}: {e}")),
                }
            }
            self.tree.clear_marks();
            self.rescan();
            self.refresh_stamps();
            if errors.is_empty() {
                self.set_status(format!("duplicated {ok} item(s)"), StatusKind::Ok);
            } else {
                self.set_status(errors.join("; "), StatusKind::Error);
            }
            return;
        }
        let Some(rel) = self.tree.selected_rel() else {
            return;
        };
        match self.project.coll.duplicate(&rel) {
            Ok(new_rel) => {
                self.rescan();
                self.refresh_stamps();
                self.tree.select_rel(&new_rel);
                self.set_status(
                    format!("duplicated as {}", name_of(&new_rel)),
                    StatusKind::Ok,
                );
            }
            Err(e) => self.set_status(e.to_string(), StatusKind::Error),
        }
    }

    pub(super) fn tree_delete(&mut self) {
        let rels = self.tree.pruned_marks();
        if !rels.is_empty() {
            let names: Vec<String> = rels
                .iter()
                .take(5)
                .map(|r| name_of(r).to_string())
                .collect();
            let more = if rels.len() > 5 {
                format!(" and {} more", rels.len() - 5)
            } else {
                String::new()
            };
            self.overlay = Some(Overlay::Confirm(Confirm::new(
                "Delete marked items",
                format!(
                    "Delete {} marked item(s): {}{}? This removes them from disk.",
                    rels.len(),
                    names.join(", "),
                    more
                ),
                vec!["Delete".into(), "Cancel".into()],
                ConfirmAction::DeleteMany(rels),
            )));
            return;
        }
        let Some(row) = self.tree.selected_row().cloned() else {
            return;
        };
        let what = if row.is_folder() {
            "folder and everything in it"
        } else {
            "request"
        };
        self.overlay = Some(Overlay::Confirm(Confirm::new(
            "Delete",
            format!(
                "Delete the {what} \"{}\"? This removes it from disk.",
                row.name
            ),
            vec!["Delete".into(), "Cancel".into()],
            ConfirmAction::Delete(row.rel),
        )));
    }

    pub(super) fn tree_move(&mut self) {
        let rels = self.tree.pruned_marks();
        if !rels.is_empty() {
            let folders: Vec<String> = self
                .tree
                .all_folders()
                .into_iter()
                .filter(|f| {
                    !rels
                        .iter()
                        .any(|rel| *f == *rel || f.starts_with(&format!("{rel}/")))
                })
                .collect();
            if folders.is_empty() {
                self.set_status(
                    "there is no valid folder to move the marked items to",
                    StatusKind::Info,
                );
                return;
            }
            let labels = folders
                .iter()
                .map(|f| {
                    if f.is_empty() {
                        "/ (collection root)".to_string()
                    } else {
                        format!("/{f}")
                    }
                })
                .collect();
            self.overlay = Some(Overlay::Picker(Picker {
                details: folders,
                ..Picker::new(
                    &format!("Move {} marked items to", rels.len()),
                    labels,
                    vec![],
                    PickAction::MoveMany(rels),
                    None,
                )
            }));
            return;
        }
        let Some(rel) = self.tree.selected_rel() else {
            return;
        };
        let folders: Vec<String> = self
            .tree
            .all_folders()
            .into_iter()
            .filter(|f| *f != rel && !f.starts_with(&format!("{rel}/")) && f != parent_rel(&rel))
            .collect();
        if folders.is_empty() {
            self.set_status(
                "there is no other folder to move to (create one with N)",
                StatusKind::Info,
            );
            return;
        }
        let labels = folders
            .iter()
            .map(|f| {
                if f.is_empty() {
                    "/ (collection root)".to_string()
                } else {
                    format!("/{f}")
                }
            })
            .collect();
        self.overlay = Some(Overlay::Picker(Picker {
            details: folders,
            ..Picker::new(
                &format!("Move \"{}\" to", name_of(&rel)),
                labels,
                vec![],
                PickAction::MoveTo(rel),
                None,
            )
        }));
    }

    /// Moves a node, updating open tabs that point into it.
    pub fn move_node(&mut self, rel: &str, folder: &str) {
        let was_folder = self.tree.root.find_folder(rel).is_some();
        match self.project.coll.move_to(rel, folder) {
            Ok(new_rel) => {
                self.repath_tabs(rel, &new_rel, was_folder);
                self.rescan();
                self.refresh_stamps();
                self.tree.select_rel(&new_rel);
                self.set_status(format!("moved to {new_rel}"), StatusKind::Ok);
            }
            Err(e) => self.set_status(e.to_string(), StatusKind::Error),
        }
    }

    /// Moves several marked paths into `folder`, pre-checking collisions.
    pub(super) fn move_many(&mut self, rels: &[String], folder: &str) {
        let rels: Vec<String> = rels
            .iter()
            .filter(|rel| parent_rel(rel) != folder)
            .cloned()
            .collect();
        if rels.is_empty() {
            self.set_status(
                "the marked items are already in that folder",
                StatusKind::Info,
            );
            return;
        }
        let mut conflicts = Vec::new();
        for rel in &rels {
            let file = rel.rsplit('/').next().unwrap_or(rel.as_str());
            let dest = sendito_store::collection::join_rel(folder, file);
            if self.project.coll.abs(&dest).exists() {
                conflicts.push(dest);
            }
        }
        if !conflicts.is_empty() {
            self.set_status(
                format!("not moved: target exists: {}", conflicts.join(", ")),
                StatusKind::Error,
            );
            return;
        }
        let mut moved = 0usize;
        let mut errors = Vec::new();
        for rel in rels {
            let was_folder = self.tree.root.find_folder(&rel).is_some();
            match self.project.coll.move_to(&rel, folder) {
                Ok(new_rel) => {
                    self.repath_tabs(&rel, &new_rel, was_folder);
                    moved += 1;
                }
                Err(e) => errors.push(format!("{rel}: {e}")),
            }
        }
        self.tree.clear_marks();
        self.rescan();
        self.refresh_stamps();
        if errors.is_empty() {
            self.set_status(format!("moved {moved} item(s) to {folder}"), StatusKind::Ok);
        } else {
            self.set_status(errors.join("; "), StatusKind::Error);
        }
    }

    /// Deletes several marked paths.
    pub(super) fn delete_many(&mut self, rels: &[String]) {
        let mut deleted = 0usize;
        let mut errors = Vec::new();
        for rel in rels {
            match self.project.coll.delete(rel) {
                Ok(()) => {
                    for t in &mut self.tabs {
                        if t.path
                            .as_deref()
                            .is_some_and(|p| crate::tree::repath(p, rel, "").is_some())
                        {
                            t.path = None;
                            t.set_saved(None);
                            t.name = format!("{} (deleted)", t.name);
                        }
                    }
                    self.tree.forget_favorites(rel);
                    self.tree.forget_marks(rel);
                    deleted += 1;
                }
                Err(e) => errors.push(format!("{rel}: {e}")),
            }
        }
        self.tree.clear_marks();
        self.session_dirty = true;
        self.rescan();
        self.refresh_stamps();
        if errors.is_empty() {
            self.set_status(format!("deleted {deleted} item(s)"), StatusKind::Ok);
        } else {
            self.set_status(errors.join("; "), StatusKind::Error);
        }
    }

    /// Toggles the favorite of the tree's selected request, or with another
    /// focus, of the active tab's request.
    pub(super) fn toggle_favorite(&mut self) {
        if self.focus == Focus::Sidebar
            && self.sidebar_mode == SidebarMode::Tree
            && !self.tree.marked.is_empty()
        {
            let rels: Vec<String> = self
                .tree
                .pruned_marks()
                .into_iter()
                .filter(|r| self.tree.root.find_request(r).is_some())
                .collect();
            if rels.is_empty() {
                self.set_status("only requests can be favorites", StatusKind::Info);
                return;
            }
            let mut n = 0usize;
            for rel in &rels {
                self.tree.toggle_favorite(rel);
                n += 1;
            }
            self.session_dirty = true;
            self.set_status(
                format!("toggled favorite of {n} request(s)"),
                StatusKind::Ok,
            );
            return;
        }
        let rel = if self.focus == Focus::Sidebar && self.sidebar_mode == SidebarMode::Tree {
            match self.tree.selected_row() {
                Some(r) if r.is_folder() => {
                    self.set_status("only requests can be favorites", StatusKind::Info);
                    return;
                }
                r => r.map(|r| r.rel.clone()),
            }
        } else {
            match self.tab() {
                Some(t) if t.folder.is_some() => {
                    self.set_status("only requests can be favorites", StatusKind::Info);
                    return;
                }
                Some(t) if t.path.is_none() => {
                    self.set_status("save the request first", StatusKind::Info);
                    return;
                }
                t => t.and_then(|t| t.path.clone()),
            }
        };
        let Some(rel) = rel else { return };
        let msg = if self.tree.toggle_favorite(&rel) {
            "added to favorites"
        } else {
            "removed from favorites"
        };
        self.session_dirty = true;
        self.set_status(format!("{msg}: {}", name_of(&rel)), StatusKind::Ok);
    }

    /// Moves the paths of open tabs and favorites into a renamed or moved
    /// node. `folder` also moves the folder a folder tab edits.
    pub(super) fn repath_tabs(&mut self, old: &str, new: &str, folder: bool) {
        for t in &mut self.tabs {
            if let Some(p) = t.path.as_deref().and_then(|p| repath(p, old, new)) {
                if t.path.as_deref() == Some(old) {
                    t.name = name_of(new).to_string();
                }
                t.path = Some(p);
            }
            if folder && let Some(f) = t.folder.as_deref().and_then(|f| repath(f, old, new)) {
                t.folder = Some(f);
            }
        }
        self.tree.repath_favorites(old, new);
        self.tree.repath_marks(old, new);
        self.session_dirty = true;
    }
}
