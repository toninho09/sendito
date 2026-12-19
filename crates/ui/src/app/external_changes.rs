//! What changed outside Sendito while it runs: a request file written by
//! another program, the config, a theme. `tick` looks at most every 2 seconds.

use super::*;

/// The stamps of the files that Sendito reads and does not write itself.
pub(super) fn watch_stamps(project: &crate::runner::Project) -> sendito_store::watch::Stamps {
    let mut config = vec![
        sendito_store::config::project_path(&project.root),
        project.root.join(".sendito").join("collection.toml"),
    ];
    config.extend(project.global_config.iter().cloned());
    if let Ok(rd) = std::fs::read_dir(project.envs.env_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "toml")
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            {
                config.push(p);
            }
        }
    }
    sendito_store::watch::now(&project.coll, &config, &project.theme_dirs)
}

/// The names for a status message: the first three, then `+N more`.
fn name_list(names: &[String]) -> String {
    let shown = names.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    match names.len().checked_sub(3) {
        Some(rest) if rest > 0 => format!("{shown} +{rest} more"),
        _ => shown,
    }
}

impl App {
    /// Reads again what changed on disk, at most every 2 seconds. Returns
    /// whether something was reloaded.
    pub(super) fn reload_external_changes(&mut self) -> bool {
        if self.stamps.1.elapsed() < Duration::from_secs(2) {
            return false;
        }
        let now = self.read_stamps();
        let old = std::mem::replace(&mut self.stamps, (now.clone(), Instant::now())).0;
        let mut reloaded = false;
        if now.collection != old.collection {
            self.collection_changed();
            reloaded = true;
        }
        if now.config != old.config {
            self.config_changed();
            reloaded = true;
        }
        if now.themes != old.themes {
            self.reload_themes();
            reloaded = true;
        }
        reloaded
    }

    fn read_stamps(&self) -> sendito_store::watch::Stamps {
        watch_stamps(&self.project)
    }

    /// Notes what is on disk now, after a write by Sendito itself, so that
    /// the write is not taken for an external change.
    pub(crate) fn refresh_stamps(&mut self) {
        self.stamps = (self.read_stamps(), Instant::now());
    }

    /// A request file was added, removed or written outside Sendito: the
    /// tree is read again, then each open tab against its file. A clean tab
    /// takes the new file; a dirty tab keeps its edits and is told.
    fn collection_changed(&mut self) {
        self.rescan();
        let mut notes: Vec<String> = Vec::new();
        let mut changed: Vec<String> = Vec::new();
        let mut gone: Vec<String> = Vec::new();
        let mut failed: Vec<String> = Vec::new();
        for i in 0..self.tabs.len() {
            let Some(rel) = self.tabs[i].path.clone() else {
                continue;
            };
            if self.tabs[i].folder.is_some() || self.tabs[i].running.is_some() {
                continue;
            }
            match self.project.coll.load(&rel) {
                Ok(disk) if disk == self.tabs[i].model => self.tabs[i].external = false,
                Ok(disk) if !self.tabs[i].dirty() => {
                    self.reload_tab(i, disk);
                    notes.push(format!("{rel} reloaded"));
                }
                Ok(disk) => {
                    // The file no longer holds what the tab loaded: said once,
                    // until the tab is saved or loaded again.
                    if Some(&disk) != self.tabs[i].saved() && !self.tabs[i].external {
                        self.tabs[i].external = true;
                        changed.push(rel);
                    }
                }
                Err(e) if !self.tabs[i].external => {
                    self.tabs[i].external = true;
                    let is_gone = matches!(
                        &e,
                        sendito_store::StoreError::Io { source, .. }
                            if source.kind() == std::io::ErrorKind::NotFound
                    );
                    if is_gone {
                        gone.push(rel);
                    } else {
                        failed.push(format!(
                            "{rel} changed on disk and cannot be loaded: {e}; Ctrl+S overwrites it"
                        ));
                    }
                }
                Err(_) => {}
            }
        }
        let mut parts: Vec<String> = Vec::new();
        if !changed.is_empty() {
            let names = name_list(&changed);
            parts.push(if changed.len() == 1 {
                format!("{names} changed on disk: :revert loads the file, Ctrl+S overwrites")
            } else {
                format!(
                    "{} files changed on disk: :revert loads the file, Ctrl+S overwrites — {names}",
                    changed.len()
                )
            });
        }
        if !gone.is_empty() {
            let names = name_list(&gone);
            let count = if gone.len() == 1 {
                "1 file".to_string()
            } else {
                format!("{} files", gone.len())
            };
            parts.push(format!(
                "{count} gone from disk: Ctrl+S writes it again — {names}"
            ));
        }
        parts.extend(failed);
        if !parts.is_empty() {
            self.set_status(parts.join("; "), StatusKind::Warn);
        } else if !notes.is_empty() {
            self.set_status(notes.join(", "), StatusKind::Info);
        }
    }

    /// Replaces the request of tab `i` by `req`, as a tab just opened: the
    /// response and the jq history stay.
    fn reload_tab(&mut self, i: usize, req: Request) {
        let mut tab = Tab::new(
            self.tabs[i].id,
            self.tabs[i].path.clone(),
            self.tabs[i].name.clone(),
            &req,
            Some(req.clone()),
        );
        tab.ed.set_vim(self.vim);
        tab.refresh_model();
        let old = &mut self.tabs[i];
        let same_kind = tab.ed.kind == old.ed.kind;
        tab.response = old.response.take();
        tab.resp_tab = old.resp_tab;
        if same_kind {
            tab.req_tab = old.req_tab;
        }
        tab.field = old.field.min(tab.fields().len().saturating_sub(1));
        tab.running = old.running.take();
        tab.watch = old.watch.take();
        tab.services = old.services.take();
        tab.mcp = std::mem::take(&mut old.mcp);
        tab.mcp_tools_server = std::mem::take(&mut old.mcp_tools_server);
        tab.mcp_tools_error = old.mcp_tools_error.take();
        tab.schema_error = old.schema_error.take();
        tab.graphql_schema = old.graphql_schema.take();
        tab.graphql_source = std::mem::take(&mut old.graphql_source);
        tab.origin = old.origin.take();
        tab.origin_path = old.origin_path.take();
        tab.pinned = old.pinned;
        tab.jq_history = std::mem::take(&mut old.jq_history);
        self.tabs[i] = tab;
        self.complete = None;
    }

    /// The config files changed: read them again and apply what runs live
    /// (the key bindings, vim mode, the theme, the collection settings).
    fn config_changed(&mut self) {
        let project = sendito_store::config::project_path(&self.project.root);
        let (config, warnings) =
            sendito_store::config::load(self.project.global_config.as_deref(), Some(&project));
        self.project.config = config;
        let problems = self.project.apply_config();
        self.rescan();
        self.refresh_names();
        self.active_env_production = self
            .active_env
            .as_deref()
            .is_some_and(|e| self.project.envs.is_production(e));
        let (keymap, kw) = Keymap::defaults().with_overrides(&self.project.config.keymap);
        self.keymap = keymap;
        let vim = self.project.config.ui.vim_mode;
        if vim != self.vim {
            self.vim = vim;
            for t in &mut self.tabs {
                t.ed.set_vim(vim);
            }
        }
        let env_warning = self.apply_env_theme();
        self.load_folders();
        // The ignore list may have changed: stamp the collection again.
        self.refresh_stamps();
        let mut notes = warnings;
        notes.extend(problems);
        notes.extend(kw);
        notes.extend(env_warning);
        if notes.is_empty() {
            self.set_status("config reloaded", StatusKind::Info);
        } else {
            self.set_status(
                format!("config reloaded: {}", notes.join("; ")),
                StatusKind::Warn,
            );
        }
    }

    /// `:revert`: loads the file of the active tab again, dropping its
    /// edits. A dirty tab asks first.
    pub(super) fn revert_command(&mut self) {
        let Some(t) = self.tab() else { return };
        let Some(rel) = t.path.clone() else {
            self.set_status("this tab has no file to load", StatusKind::Error);
            return;
        };
        if t.dirty() {
            let (id, name) = (t.id, t.title());
            self.overlay = Some(Overlay::Confirm(Confirm::new(
                "Drop the edits?",
                format!("\"{name}\" has unsaved edits. Load {rel} from disk?"),
                vec!["Drop edits".into(), "Keep editing".into()],
                ConfirmAction::Revert(id),
            )));
            return;
        }
        self.revert_tab(t.id);
    }

    /// Loads the file of tab `id` again and drops its edits.
    pub(super) fn revert_tab(&mut self, id: u64) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let Some(rel) = self.tabs[i].path.clone() else {
            return;
        };
        match self.project.coll.load(&rel) {
            Ok(req) => {
                self.reload_tab(i, req);
                self.set_status(format!("{rel} loaded again"), StatusKind::Ok);
            }
            Err(e) => self.set_status(format!("cannot load {rel}: {e}"), StatusKind::Error),
        }
    }
}
