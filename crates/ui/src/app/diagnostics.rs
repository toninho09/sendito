//! The local diagnostics refresh and the Problems overlay.

use super::*;

impl App {
    /// Recomputes diagnostics of tabs whose pause ended. Returns whether any
    /// diagnostics changed.
    pub(super) fn run_due_diagnostics(&mut self, now: Instant) -> bool {
        let due: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(i, t)| t.diag_due.is_some_and(|d| now >= d).then_some(i))
            .collect();
        if due.is_empty() {
            return false;
        }
        let mut changed = false;
        for i in due {
            self.tabs[i].diag_due = None;
            let scope = self.diagnostic_scope(&self.tabs[i]);
            let list = crate::diagnostics::diagnose_tab(&mut self.tabs[i], &scope);
            if self.tabs[i].diagnostics != list {
                self.tabs[i].diagnostics = list;
                changed = true;
            }
        }
        changed
    }

    /// The names of the active environment and the folders of the tab.
    fn diagnostic_scope(&self, tab: &Tab) -> Scope {
        let mut scope = self.names.clone();
        let path = tab.path.clone().or_else(|| tab.origin_path.clone());
        if let Ok(chain) = runner::folder_chain(&self.project.root, path.as_deref()) {
            runner::add_folder_vars(&mut scope, &chain);
        }
        scope
    }

    pub(super) fn open_problems(&mut self) {
        let Some(idx) = self.tabs.get(self.active).map(|_| self.active) else {
            return;
        };
        let scope = self.diagnostic_scope(&self.tabs[idx]);
        let list = crate::diagnostics::diagnose_tab(&mut self.tabs[idx], &scope);
        self.tabs[idx].diagnostics = list;
        let tab_id = self.tabs[idx].id;
        let items = self.tabs[idx].diagnostics.clone();
        if items.is_empty() {
            return self.set_status("no problems in this request", StatusKind::Info);
        }
        self.overlay = Some(Overlay::Problems(ProblemsView {
            tab_id,
            items,
            sel: 0,
        }));
    }

    pub(super) fn problems_key(&mut self, p: &mut ProblemsView, key: KeyEvent) -> bool {
        let n = p.items.len();
        match key.code {
            KeyCode::Esc => false,
            KeyCode::Up | KeyCode::Char('k') => {
                p.sel = crate::list::step(p.sel, -1, n);
                true
            }
            KeyCode::Down | KeyCode::Char('j') => {
                p.sel = crate::list::step(p.sel, 1, n);
                true
            }
            KeyCode::Enter => {
                if let Some(d) = p.items.get(p.sel).cloned() {
                    self.jump_to_diagnostic(p.tab_id, &d);
                }
                false
            }
            _ => true,
        }
    }

    fn jump_to_diagnostic(&mut self, tab_id: u64, d: &crate::diagnostics::Diagnostic) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        self.active = idx;
        self.focus = Focus::ReqBody;
        let Some(field) = d.field else {
            self.set_status(d.message.clone(), StatusKind::Warn);
            return;
        };
        let t = &mut self.tabs[idx];
        if let Some(section) = d.script_section {
            t.ed.script_section = section;
        } else {
            match field {
                Field::ScriptPre => t.ed.script_section = 0,
                Field::ScriptExtract => t.ed.script_section = 1,
                Field::ScriptAssert => t.ed.script_section = 2,
                Field::ScriptCode => t.ed.script_section = 3,
                _ => {}
            }
        }
        // Find the request tab that holds the field.
        let mut found = None;
        for i in 0..t.ed.tab_names().len() {
            if let Some(pos) = t.ed.fields(i).iter().position(|f| *f == field) {
                found = Some((i, pos));
                break;
            }
        }
        if let Some((rt, pos)) = found {
            t.req_tab = rt;
            t.field = pos;
        }
        if let Some(f) = t.ed.text_mut(field) {
            let row = d.line.min(f.line_count().saturating_sub(1));
            f.move_to(Pos { row, col: d.col });
        } else if let Some(table) = t.ed.table_mut(field) {
            table.sel_row = d.line.min(table.rows.len().saturating_sub(1));
            table.sel_col = 0;
        }
    }

    pub(super) fn toggle_comment_command(&mut self) {
        let field = self.tab().and_then(|t| t.current_field());
        let (kind, body_kind, graphql_section) = match self.tab() {
            Some(t) => (t.ed.kind, t.ed.body_kind, t.ed.graphql_section),
            None => return,
        };
        let prefix = match field {
            Some(Field::ScriptCode) => Some("--"),
            Some(Field::BodyText)
                if kind == Kind::Http && body_kind == BodyKind::GraphQL && graphql_section == 0 =>
            {
                Some("#")
            }
            _ => None,
        };
        let Some(prefix) = prefix else {
            return self.set_status("no comment syntax in this field", StatusKind::Warn);
        };
        let changed = self
            .focused_text()
            .is_some_and(|e| e.toggle_comment(prefix));
        if changed {
            self.changed();
            self.set_status("toggled comment", StatusKind::Info);
        }
    }
}
