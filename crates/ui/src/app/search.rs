//! Full-text search: background index, schedule, results and jumps.

use super::*;
use crate::search::{IndexContext, SearchHit, SearchIndex, SearchKind, SearchTarget};

impl App {
    fn clear_search_rows(&mut self) {
        if let Some(Overlay::Palette(p)) = &mut self.overlay {
            p.items
                .retain(|(item, _, _)| !matches!(item, PaletteItem::SearchHit { .. }));
        }
    }

    pub(super) fn reset_search(&mut self) {
        self.search_hits.clear();
        self.clear_search_rows();
        self.search_index = None;
        self.search_due = None;
        self.search_seq += 1;
        if let Some(j) = self.search_job.take() {
            j.abort();
        }
    }

    pub(super) fn schedule_search(&mut self, query: &str) {
        self.search_query = query.to_string();
        self.search_seq += 1;
        self.search_hits.clear();
        self.clear_search_rows();
        let (only, rest) = crate::search::split_query(query);
        let empty = rest.trim().is_empty();
        let legacy = empty && matches!(only, Some(SearchKind::History | SearchKind::Snippet));
        if legacy
            || (empty && only.is_none())
            || (only.is_none() && rest.trim().chars().count() < 2)
        {
            self.search_due = None;
            if let Some(j) = self.search_job.take() {
                j.abort();
            }
            return;
        }
        self.search_due = Some(Instant::now() + Duration::from_millis(300));
    }

    /// Runs the search whose typing pause ended. Returns whether a search
    /// started.
    pub(super) fn run_search_due(&mut self, now: Instant) -> bool {
        if self.search_due.is_none_or(|d| now < d) {
            return false;
        }
        self.search_due = None;
        let (only, rest) = crate::search::split_query(&self.search_query);
        let empty = rest.trim().is_empty();
        let legacy = empty && matches!(only, Some(SearchKind::History | SearchKind::Snippet));
        if legacy
            || (empty && only.is_none())
            || (only.is_none() && rest.trim().chars().count() < 2)
        {
            return false;
        }
        if let Some(j) = self.search_job.take() {
            j.abort();
        }
        let query = self.search_query.clone();
        let seq = self.search_seq;
        let tx = self.tx.clone();
        let root = self.project.root.clone();
        let ctx = IndexContext {
            root: root.clone(),
            name: self.project.name.clone(),
            ignore: self.project.config.collection.ignore.clone(),
            global_config: self.project.global_config.clone(),
        };
        let existing = self.search_index.clone();
        let history = self.history.clone().unwrap_or_default();
        let job = self.rt.spawn(async move {
            let (index, built) = match existing {
                Some(i) => (i, None),
                None => {
                    let i = std::sync::Arc::new(
                        tokio::task::spawn_blocking(move || crate::search::build_index(&ctx))
                            .await
                            .unwrap_or_default(),
                    );
                    (i.clone(), Some(i))
                }
            };
            let search_root = root.clone();
            let hits = tokio::task::spawn_blocking(move || {
                crate::search::search(&index, &query, &history, &search_root)
            })
            .await
            .unwrap_or_default();
            let _ = tx.send(AppMsg::Search {
                seq,
                hits,
                index: built,
            });
        });
        self.search_job = Some(job);
        true
    }

    pub(super) fn on_search(
        &mut self,
        seq: u64,
        hits: Vec<SearchHit>,
        index: Option<std::sync::Arc<SearchIndex>>,
    ) {
        if seq != self.search_seq {
            return;
        }
        if let Some(i) = index {
            self.search_index = Some(i);
        }
        self.search_hits = hits;
        let rows: Vec<(PaletteItem, String, String)> = self
            .search_hits
            .iter()
            .enumerate()
            .map(|(index, hit)| {
                (
                    PaletteItem::SearchHit {
                        index,
                        kind: hit.kind,
                    },
                    hit.label.clone(),
                    hit.detail.clone(),
                )
            })
            .collect();
        if let Some(Overlay::Palette(p)) = &mut self.overlay {
            p.items
                .retain(|(item, _, _)| !matches!(item, PaletteItem::SearchHit { .. }));
            p.items.extend(rows);
            let vis = p.visible().len();
            p.sel = p.sel.min(vis.saturating_sub(1));
        }
    }

    pub(super) fn open_search_hit(&mut self, index: usize) {
        let Some(hit) = self.search_hits.get(index).cloned() else {
            return;
        };
        match hit.target {
            SearchTarget::RequestField {
                rel,
                req_tab,
                field,
                line,
                section,
            } => {
                self.open_request(&rel);
                let Some(tab_idx) = self
                    .tabs
                    .iter()
                    .position(|t| t.path.as_deref() == Some(rel.as_str()))
                else {
                    return;
                };
                self.active = tab_idx;
                self.focus = Focus::ReqBody;
                let t = &mut self.tabs[tab_idx];
                match field {
                    Field::ScriptPre => t.ed.script_section = 0,
                    Field::ScriptExtract => t.ed.script_section = 1,
                    Field::ScriptAssert => t.ed.script_section = 2,
                    Field::ScriptCode => t.ed.script_section = section.unwrap_or(3),
                    _ => {}
                }
                if field == Field::BodyText
                    && t.ed.body_kind == sendito_core::BodyKind::GraphQL
                    && let Some(s) = section
                {
                    t.ed.graphql_section = s.min(2);
                }
                t.req_tab = req_tab.min(t.ed.tab_names().len().saturating_sub(1));
                if let Some(pos) = t.ed.fields(t.req_tab).iter().position(|f| *f == field) {
                    t.field = pos;
                }
                if let Some(ed) = t.ed.text_mut(field) {
                    let row = line.min(ed.line_count().saturating_sub(1));
                    ed.move_to(Pos { row, col: 0 });
                    ed.scroll_row = row.saturating_sub(3);
                } else if let Some(tbl) = t.ed.table_mut(field) {
                    tbl.sel_row = line.min(tbl.rows.len().saturating_sub(1));
                    tbl.sel_col = 0;
                }
            }
            SearchTarget::Folder { rel, docs } => {
                self.open_folder(&rel);
                if docs
                    && let Some(t) = self.tab_mut()
                    && let Some(i) = t.ed.tab_names().iter().position(|n| *n == "Docs")
                {
                    t.req_tab = i;
                    t.field = 0;
                }
            }
            SearchTarget::Env { name, row } => {
                self.clear_transient_status();
                self.env_list = self.project.envs.list();
                let mut envs = vec![COLLECTION_ENV.to_string()];
                envs.extend(self.env_list.iter().cloned());
                let current = envs.iter().position(|e| *e == name).unwrap_or(0);
                let mut ed = EnvEditor {
                    envs,
                    current,
                    ..EnvEditor::default()
                };
                self.load_env_into(&mut ed);
                ed.focus = EnvFocus::Table;
                ed.table.sel_row = row.min(ed.table.rows.len().saturating_sub(1));
                ed.table.sel_col = 0;
                self.overlay = Some(Overlay::Env(ed));
            }
            SearchTarget::Example { request, name } => {
                self.open_request(&request);
                self.show_example(&name);
            }
            SearchTarget::History { index, ts, target } => {
                self.open_history_entry(index, &ts, &target)
            }
            SearchTarget::Snippet { body } => self.insert_snippet(&body),
        }
    }
}
