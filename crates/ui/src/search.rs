//! Full-text search over the collection, snippets, environments, examples,
//! and (with limits) history responses.

use std::path::{Path, PathBuf};

use sendito_core::model::Request;
use sendito_store::history::HistoryEntry;
use sendito_store::{Folder, collection::Collection};

use crate::tab::{Field, Tab};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchKind {
    Body,
    Header,
    Script,
    Env,
    Folder,
    Desc,
    Example,
    History,
    Snippet,
}

impl SearchKind {
    pub const ALL: [SearchKind; 9] = [
        SearchKind::Body,
        SearchKind::Header,
        SearchKind::Script,
        SearchKind::Env,
        SearchKind::Folder,
        SearchKind::Desc,
        SearchKind::Example,
        SearchKind::History,
        SearchKind::Snippet,
    ];

    pub fn prefix(self) -> &'static str {
        match self {
            SearchKind::Body => "body",
            SearchKind::Header => "header",
            SearchKind::Script => "script",
            SearchKind::Env => "env",
            SearchKind::Folder => "folder",
            SearchKind::Desc => "desc",
            SearchKind::Example => "example",
            SearchKind::History => "history",
            SearchKind::Snippet => "snippet",
        }
    }

    pub fn parse_prefix(s: &str) -> Option<SearchKind> {
        Self::ALL.into_iter().find(|k| k.prefix() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            SearchKind::Body => "Body",
            SearchKind::Header => "Header",
            SearchKind::Script => "Script",
            SearchKind::Env => "Env",
            SearchKind::Folder => "Folder",
            SearchKind::Desc => "Desc",
            SearchKind::Example => "Example",
            SearchKind::History => "History",
            SearchKind::Snippet => "Snippet",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchTarget {
    RequestField {
        rel: String,
        req_tab: usize,
        field: Field,
        line: usize,
        section: Option<usize>,
    },
    Folder {
        rel: String,
        docs: bool,
    },
    Env {
        name: String,
        row: usize,
    },
    Example {
        request: String,
        name: String,
    },
    History {
        index: usize,
        ts: String,
        target: String,
    },
    Snippet {
        body: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub kind: SearchKind,
    pub label: String,
    pub detail: String,
    pub target: SearchTarget,
}

#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub kind: SearchKind,
    pub name: String,
    pub detail: String,
    pub text: String,
    pub target: SearchTarget,
}

#[derive(Debug, Default)]
pub struct SearchIndex {
    pub(crate) entries: Vec<Entry>,
}

/// Everything the index builder needs, captured on the UI thread.
pub struct IndexContext {
    pub root: PathBuf,
    pub name: String,
    pub ignore: Vec<String>,
    pub global_config: Option<PathBuf>,
}

fn field_kind(f: Field) -> SearchKind {
    match f {
        Field::Description | Field::DocsPreview => SearchKind::Desc,
        Field::ScriptPre | Field::ScriptExtract | Field::ScriptAssert | Field::ScriptCode => {
            SearchKind::Script
        }
        Field::Headers | Field::Params | Field::Metadata => SearchKind::Header,
        _ => SearchKind::Body,
    }
}

fn walk_folders(f: &Folder, out: &mut Vec<(String, String)>) {
    out.push((f.rel.clone(), f.name.clone()));
    for sub in &f.folders {
        walk_folders(sub, out);
    }
}

/// Builds the index. It runs off the UI thread.
pub fn build_index(ctx: &IndexContext) -> SearchIndex {
    let coll = Collection::new(ctx.root.clone(), ctx.ignore.clone());
    let tree = match coll.scan() {
        Ok(t) => t,
        Err(_) => return SearchIndex::default(),
    };
    let mut entries = Vec::new();
    // Requests and their fields.
    let all = tree.all_requests();
    for r in &all {
        let Ok(req) = coll.load(&r.rel) else {
            continue;
        };
        index_request(&mut entries, &req, &r.rel, &r.name);
        // Saved examples of this request.
        if let Ok(names) = sendito_store::examples::list(&coll, &r.rel) {
            for name in names {
                if let Ok(ex) = sendito_store::examples::load(&coll, &r.rel, &name) {
                    let mut text = String::new();
                    for (n, v) in &ex.headers {
                        text.push_str(&format!("{n}: {v}\n"));
                    }
                    text.push_str(&String::from_utf8_lossy(&ex.body));
                    if !text.trim().is_empty() {
                        let label = format!("{}/{}", r.name, name);
                        entries.push(Entry {
                            kind: SearchKind::Example,
                            name: label.clone(),
                            detail: r.rel.clone(),
                            text: format!("{label}\n{text}"),
                            target: SearchTarget::Example {
                                request: r.rel.clone(),
                                name,
                            },
                        });
                    }
                }
            }
        }
    }
    // Folder settings and descriptions.
    let mut folders = Vec::new();
    walk_folders(&tree, &mut folders);
    for (rel, name) in &folders {
        let path = if rel.is_empty() {
            ctx.root.join("folder.toml")
        } else {
            ctx.root.join(rel).join("folder.toml")
        };
        if let Ok(text) = std::fs::read_to_string(&path) {
            if text.trim().is_empty() {
                continue;
            }
            let label = if rel.is_empty() {
                ctx.name.clone()
            } else {
                name.clone()
            };
            entries.push(Entry {
                kind: SearchKind::Folder,
                name: label.clone(),
                detail: if rel.is_empty() {
                    "folder.toml".into()
                } else {
                    format!("{rel}/folder.toml")
                },
                text: format!("{label}\n{text}"),
                target: SearchTarget::Folder {
                    rel: rel.clone(),
                    docs: false,
                },
            });
            if let Ok(settings) =
                sendito_store::folder::parse(&std::fs::read_to_string(&path).unwrap_or_default())
                && !settings.description.trim().is_empty()
            {
                entries.push(Entry {
                    kind: SearchKind::Desc,
                    name: label,
                    detail: if rel.is_empty() {
                        "folder.toml".into()
                    } else {
                        format!("{rel}/folder.toml")
                    },
                    text: settings.description,
                    target: SearchTarget::Folder {
                        rel: rel.clone(),
                        docs: true,
                    },
                });
            }
        }
    }
    // Environments: names and non-secret plain values only.
    let env_dir = ctx.root.join(".sendito").join("environments");
    let mut env_files = vec![(
        sendito_store::env::COLLECTION_ENV.to_string(),
        ctx.root.join(".sendito").join("collection.toml"),
    )];
    if let Ok(dir) = std::fs::read_dir(&env_dir) {
        let mut names: Vec<(String, PathBuf)> = dir
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let name = p.file_stem()?.to_str()?.to_string();
                (p.extension().and_then(|x| x.to_str()) == Some("toml") && !name.starts_with('.'))
                    .then_some((name, p))
            })
            .collect();
        names.sort();
        env_files.extend(names);
    }
    for (name, path) in env_files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(env) = sendito_store::env::parse_env(&name, &text) else {
            continue;
        };
        let display = if name == sendito_store::env::COLLECTION_ENV {
            "collection variables".to_string()
        } else {
            name.clone()
        };
        if env.vars.is_empty() {
            entries.push(Entry {
                kind: SearchKind::Env,
                name: display.clone(),
                detail: format!("{name}.toml"),
                text: display.clone(),
                target: SearchTarget::Env {
                    name: name.clone(),
                    row: 0,
                },
            });
            continue;
        }
        for (row, var) in env.vars.iter().enumerate() {
            let value = match &var.source {
                sendito_store::env::VarSource::Plain(v) => v.clone(),
                source => format!("({})", source.label()),
            };
            entries.push(Entry {
                kind: SearchKind::Env,
                name: display.clone(),
                detail: format!("{name}.toml"),
                text: format!("{display}: {} = {}", var.name, value),
                target: SearchTarget::Env {
                    name: name.clone(),
                    row,
                },
            });
        }
    }
    // Snippets.
    let dirs = sendito_store::snippets::dirs(ctx.global_config.as_deref(), &ctx.root);
    let (snippets, _) = sendito_store::snippets::load(&dirs);
    for s in snippets {
        entries.push(Entry {
            kind: SearchKind::Snippet,
            name: format!("{} ({})", s.name, s.lang),
            detail: format!("snippet {}", s.lang),
            text: s.body.clone(),
            target: SearchTarget::Snippet { body: s.body },
        });
    }
    SearchIndex { entries }
}

fn table_text(table: &crate::form::Table) -> String {
    table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|c| c.text())
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn push_field(
    entries: &mut Vec<Entry>,
    rel: &str,
    name: &str,
    rt: usize,
    f: Field,
    section: Option<usize>,
    text: String,
) {
    if text.trim().is_empty() {
        return;
    }
    let mut label = f.label().to_string();
    match (f, section) {
        (Field::ScriptCode, Some(4)) => label = "Lua post".into(),
        (Field::ScriptCode, Some(_)) => label = "Lua pre".into(),
        (Field::BodyText, Some(0)) => label = "Query".into(),
        (Field::BodyText, Some(1)) => label = "Variables".into(),
        (Field::BodyText, Some(2)) => label = "Operation name".into(),
        _ => {}
    }
    entries.push(Entry {
        kind: field_kind(f),
        name: format!("{name} · {label}"),
        detail: format!("{rel} · {label}"),
        text,
        target: SearchTarget::RequestField {
            rel: rel.to_string(),
            req_tab: rt,
            field: f,
            line: 0,
            section,
        },
    });
}

fn index_request(entries: &mut Vec<Entry>, req: &Request, rel: &str, name: &str) {
    let mut tab = Tab::new(
        0,
        Some(rel.to_string()),
        name.to_string(),
        req,
        Some(req.clone()),
    );
    tab.refresh_model();
    let tabs = tab.ed.tab_names().len();
    let script_tab = (0..tabs).find(|&rt| tab.ed.fields(rt).contains(&Field::ScriptSection));
    let original_script = tab.ed.script_section;
    let original_graphql = tab.ed.graphql_section;
    for rt in 0..tabs {
        if Some(rt) == script_tab {
            continue;
        }
        for f in tab.ed.fields(rt) {
            if f == Field::DocsView || f == Field::ScriptSection {
                continue;
            }
            if f.is_table() {
                let text = tab
                    .ed
                    .table_mut(f)
                    .map(|t| table_text(t))
                    .unwrap_or_default();
                push_field(entries, rel, name, rt, f, None, text);
                continue;
            }
            if f == Field::BodyText && tab.ed.body_kind == sendito_core::BodyKind::GraphQL {
                for section in 0..=2 {
                    tab.ed.graphql_section = section;
                    let text = tab
                        .ed
                        .text_mut(Field::BodyText)
                        .map(|e| e.text())
                        .unwrap_or_default();
                    push_field(entries, rel, name, rt, f, Some(section), text);
                }
                tab.ed.graphql_section = original_graphql;
                continue;
            }
            if let Some(ed) = tab.ed.text_mut(f) {
                push_field(entries, rel, name, rt, f, None, ed.text());
            }
        }
    }
    if let Some(rt) = script_tab {
        for section in 0..=4 {
            tab.ed.script_section = section;
            let fields = tab.ed.fields(rt);
            let Some(f) = fields.iter().copied().find(|f| *f != Field::ScriptSection) else {
                continue;
            };
            if f.is_table() {
                let text = tab
                    .ed
                    .table_mut(f)
                    .map(|t| table_text(t))
                    .unwrap_or_default();
                push_field(entries, rel, name, rt, f, None, text);
            } else if let Some(ed) = tab.ed.text_mut(f) {
                push_field(entries, rel, name, rt, f, Some(section), ed.text());
            }
        }
        tab.ed.script_section = original_script;
    }
}

/// The search prefixes and the remaining query text.
pub fn split_query(raw: &str) -> (Option<SearchKind>, String) {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix('@') {
        let mut it = rest.splitn(2, char::is_whitespace);
        let word = it.next().unwrap_or("");
        if let Some(kind) = SearchKind::parse_prefix(word) {
            return (Some(kind), it.next().unwrap_or("").trim().to_string());
        }
    }
    (None, t.to_string())
}

/// Runs a search. History response bodies are read with a total byte budget.
pub fn search(
    index: &SearchIndex,
    raw_query: &str,
    history: &[HistoryEntry],
    root: &Path,
) -> Vec<SearchHit> {
    let (only, query) = split_query(raw_query);
    let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    if terms.is_empty() && only.is_none() {
        return Vec::new();
    }
    let allowed = |k: SearchKind| only.is_none_or(|o| o == k);
    let matches = |text: &str| {
        let lower = text.to_lowercase();
        terms.iter().all(|t| lower.contains(t))
    };
    let preview = |text: &str| -> (usize, String) {
        for (i, line) in text.lines().enumerate() {
            let s = line.trim();
            if terms.is_empty() {
                if !s.is_empty() {
                    return (i, s.chars().take(80).collect());
                }
                continue;
            }
            let lower = line.to_lowercase();
            if terms.first().is_some_and(|t| lower.contains(t)) {
                let snippet: String = s.chars().take(80).collect();
                return (i, snippet);
            }
        }
        (0, String::new())
    };
    let mut out = Vec::new();
    let mut per_kind = [0usize; 9];
    for e in &index.entries {
        if !allowed(e.kind) || out.len() >= 50 {
            continue;
        }
        let ki = SearchKind::ALL
            .iter()
            .position(|k| *k == e.kind)
            .unwrap_or(0);
        if per_kind[ki] >= 20 || !matches(&e.text) {
            continue;
        }
        let (line, snippet) = preview(&e.text);
        let target = match &e.target {
            SearchTarget::RequestField {
                rel,
                req_tab,
                field,
                section,
                ..
            } => SearchTarget::RequestField {
                rel: rel.clone(),
                req_tab: *req_tab,
                field: *field,
                line,
                section: *section,
            },
            other => other.clone(),
        };
        out.push(SearchHit {
            kind: e.kind,
            label: if snippet.is_empty() {
                format!("{}: {}", e.kind.label(), e.name)
            } else {
                format!("{}: {}: {}", e.kind.label(), e.name, snippet)
            },
            detail: format!("{}:{}", e.detail, line + 1),
            target,
        });
        per_kind[ki] += 1;
    }
    if allowed(SearchKind::History) && out.len() < 50 {
        let mut budget: usize = 16 * 1024 * 1024;
        let path = sendito_store::history::history_path(root);
        let per = 20usize;
        let mut count = 0usize;
        for (index, entry) in history.iter().enumerate().take(2_000) {
            if count >= per || out.len() >= 50 {
                break;
            }
            let meta = format!(
                "{} {} {} {} {}",
                entry.badge,
                entry.name,
                entry.target,
                entry.env.as_deref().unwrap_or(""),
                entry.request
            );
            if matches(&meta) {
                let (_, snippet) = preview(&meta);
                out.push(SearchHit {
                    kind: SearchKind::History,
                    label: format!("History: {} {}: {}", entry.badge, entry.name, snippet),
                    detail: format!(
                        "{}:{}",
                        entry.ts.get(11..19).unwrap_or(&entry.ts),
                        entry.name
                    ),
                    target: SearchTarget::History {
                        index,
                        ts: entry.ts.clone(),
                        target: entry.target.clone(),
                    },
                });
                count += 1;
            }
            let Some(id) = &entry.response else {
                continue;
            };
            if budget == 0 || entry.size > budget as u64 {
                continue;
            }
            let Ok(ex) = sendito_store::history::load_response(&path, id) else {
                continue;
            };
            budget = budget.saturating_sub(ex.body.len());
            let Ok(text) = std::str::from_utf8(&ex.body) else {
                continue;
            };
            if matches(text) {
                let (_, snippet) = preview(text);
                out.push(SearchHit {
                    kind: SearchKind::History,
                    label: format!("History body: {} {}: {}", entry.badge, entry.name, snippet),
                    detail: format!(
                        "{}:{}",
                        entry.ts.get(11..19).unwrap_or(&entry.ts),
                        entry.name
                    ),
                    target: SearchTarget::History {
                        index,
                        ts: entry.ts.clone(),
                        target: entry.target.clone(),
                    },
                });
                count += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_prefixes() {
        assert_eq!(
            split_query("@body foo bar"),
            (Some(SearchKind::Body), "foo bar".into())
        );
        assert_eq!(split_query("foo"), (None, "foo".into()));
    }

    #[test]
    fn an_empty_prefix_lists_entries_and_multi_line_terms_match() {
        let entry = Entry {
            kind: SearchKind::Body,
            name: "q".into(),
            detail: "a.toml".into(),
            text: "foo\nbar".into(),
            target: SearchTarget::RequestField {
                rel: "a.toml".into(),
                req_tab: 0,
                field: Field::BodyText,
                line: 0,
                section: None,
            },
        };
        let index = SearchIndex {
            entries: vec![entry],
        };
        let hits = search(&index, "@body", &[], Path::new("."));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, SearchKind::Body);
        let hits = search(&index, "@body foo bar", &[], Path::new("."));
        assert_eq!(hits.len(), 1);
        assert_eq!(
            hits[0].target,
            SearchTarget::RequestField {
                rel: "a.toml".into(),
                req_tab: 0,
                field: Field::BodyText,
                line: 0,
                section: None,
            }
        );
    }
}
