//! Local validation of request editors, without sending anything.

use sendito_core::model::Source;
use sendito_core::vars::Scope;

use crate::editor::Highlight;
use crate::tab::{Field, Kind, Tab};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub field: Option<Field>,
    pub script_section: Option<usize>,
    pub line: usize,
    pub col: usize,
    pub severity: Severity,
    pub message: String,
}

impl Diagnostic {
    pub fn label(&self) -> String {
        match self.field {
            Some(f) => f.label().to_string(),
            None => "response".into(),
        }
    }
}

/// Runs all local checks for the tab. It never resolves secrets or runs Lua.
pub fn diagnose_tab(tab: &mut Tab, names: &Scope) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if tab.folder.is_some() || tab.run.is_some() {
        return out;
    }
    tab.refresh_model();
    let fields = tab.fields();
    for f in fields {
        if matches!(
            f,
            Field::ScriptCode | Field::ScriptPre | Field::ScriptExtract | Field::ScriptAssert
        ) {
            continue;
        }
        if f.is_table() {
            check_table_placeholders(tab, f, names, &mut out);
            continue;
        }
        let Some(text) = tab
            .ed
            .text_mut(f)
            .map(|e| (e.text(), e.highlight, e.byte_len()))
        else {
            continue;
        };
        let (text, highlight, len) = text;
        if len > 64 * 1024 || text.trim().is_empty() {
            continue;
        }
        if highlight == Highlight::Json {
            let probe = sendito_core::template::spans(&text).into_iter().rev().fold(
                text.clone(),
                |mut t, (span, _)| {
                    let n = span.end.saturating_sub(span.start);
                    let repl = format!("0{}", " ".repeat(n.saturating_sub(1)));
                    t.replace_range(span, &repl);
                    t
                },
            );
            if let Err(e) = serde_json::from_str::<serde::de::IgnoredAny>(&probe) {
                out.push(Diagnostic {
                    field: Some(f),
                    script_section: None,
                    line: e.line().saturating_sub(1),
                    col: e.column().saturating_sub(1),
                    severity: Severity::Error,
                    message: format!("invalid JSON: {}", e),
                });
            }
        }
        if f == Field::BodyText
            && tab.ed.kind == Kind::Http
            && tab.ed.body_kind == sendito_core::BodyKind::GraphQL
            && tab.ed.graphql_section == 0
            && let Some(issue) = sendito_core::graphql::check_query(&text)
        {
            out.push(Diagnostic {
                field: Some(f),
                script_section: None,
                line: issue.line.saturating_sub(1),
                col: issue.col.saturating_sub(1),
                severity: Severity::Error,
                message: format!("GraphQL: {}", issue.message),
            });
        }
        check_placeholders(&text, names, f, 0, &mut out);
    }
    for f in [Field::ScriptPre, Field::ScriptExtract, Field::ScriptAssert] {
        check_table_placeholders(tab, f, names, &mut out);
    }
    for (section, script) in [(3, &tab.ed.lua_pre), (4, &tab.ed.lua_post)] {
        let code = script.text();
        if let Some(issue) = sendito_core::lua_script::check_lua(&code) {
            out.push(Diagnostic {
                field: Some(Field::ScriptCode),
                script_section: Some(section),
                line: issue.line.saturating_sub(1),
                col: 0,
                severity: Severity::Error,
                message: issue.message,
            });
        }
    }
    let scripts = &tab.model.common().scripts;
    for (i, e) in scripts.extract.iter().enumerate() {
        if let Some(msg) = check_expr(e.source, &e.expr) {
            out.push(Diagnostic {
                field: Some(Field::ScriptExtract),
                script_section: None,
                line: i,
                col: 0,
                severity: Severity::Error,
                message: format!("row {}: {msg}", i + 1),
            });
        }
    }
    for (i, a) in scripts.asserts.iter().enumerate() {
        if let Some(msg) = check_expr(a.source, &a.expr) {
            out.push(Diagnostic {
                field: Some(Field::ScriptAssert),
                script_section: None,
                line: i,
                col: 0,
                severity: Severity::Error,
                message: format!("row {}: {msg}", i + 1),
            });
        }
    }
    if let Some(resp) = &tab.response
        && let Some(q) = &resp.query
        && let Some(err) = &q.error
    {
        out.push(Diagnostic {
            field: None,
            script_section: None,
            line: 0,
            col: 0,
            severity: Severity::Error,
            message: format!("jq: {err}"),
        });
    }
    out
}

fn check_expr(source: Source, expr: &str) -> Option<String> {
    match source {
        Source::Body => sendito_core::script::check_jsonpath(expr).err(),
        Source::XPath => sendito_core::check_xpath(expr).err(),
        Source::Regex => sendito_core::script::check_regex(expr).err(),
        _ => None,
    }
}

fn check_table_placeholders(tab: &mut Tab, field: Field, names: &Scope, out: &mut Vec<Diagnostic>) {
    let Some(table) = tab.ed.table_mut(field) else {
        return;
    };
    for (row, line) in table.rows.iter().enumerate() {
        for cell in &line.cells {
            if let crate::form::Cell::Text(ed) = cell
                && ed.byte_len() <= 64 * 1024
            {
                let text = ed.text();
                if !text.trim().is_empty() {
                    check_placeholders(&text, names, field, row, out);
                }
            }
        }
    }
}

fn check_placeholders(
    text: &str,
    names: &Scope,
    field: Field,
    base_line: usize,
    out: &mut Vec<Diagnostic>,
) {
    for (row, line) in text.lines().enumerate() {
        let row = base_line + row;
        for range in sendito_core::template::empty_placeholders(line) {
            let col = line[..range.start].chars().count();
            out.push(Diagnostic {
                field: Some(field),
                script_section: None,
                line: row,
                col,
                severity: Severity::Warning,
                message: "empty placeholder {{}}".into(),
            });
        }
        for (range, name) in sendito_core::template::spans(line) {
            if name.trim().is_empty() {
                continue;
            }
            let col = line[..range.start].chars().count();
            if !names.is_defined(name) {
                let msg = if name.starts_with('$') {
                    names
                        .call_error(name)
                        .map(|e| format!("{name}: {e}"))
                        .unwrap_or_else(|| format!("function or value {name} is not defined"))
                } else {
                    format!("variable {{{{{name}}}}} is not defined")
                };
                out.push(Diagnostic {
                    field: Some(field),
                    script_section: None,
                    line: row,
                    col,
                    severity: Severity::Warning,
                    message: msg,
                });
            }
        }
    }
}
