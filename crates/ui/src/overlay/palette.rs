//! The command palette and its command list.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteItem {
    Action(crate::keymap::Action),
    Open(String),
    Snippet(String),
    History {
        index: usize,
        ts: String,
        target: String,
    },
    Env(Option<String>),
    /// Applies and saves this theme.
    Theme(String),
    Command(&'static str, &'static str),
    /// Opens the settings dialog on this row.
    Setting(SettingId),
    /// Opens the help on this page: an index into `Palette::help`.
    Help(usize),
    /// A full-text search result; index into `App::search_hits`.
    SearchHit {
        index: usize,
        kind: crate::search::SearchKind,
    },
}

pub struct Palette {
    pub input: TextEditor,
    pub items: Vec<(PaletteItem, String, String)>,
    pub sel: usize,
    pub scroll: usize,
    /// A row is highlighted and Enter runs it. Always true for the app's
    /// palette (its untouched first row is harmless, see `visible`).
    pub armed: bool,
    /// The rows of the actions that do nothing in the state the palette
    /// opened in: drawn dim and listed last; Enter refuses them.
    pub inert: Vec<usize>,
    /// The pages of the help a `Help: <name>` row opens: the name and the
    /// text in lowercase, which the search also matches.
    pub help: Vec<(String, String)>,
    /// The position in the app's command history the input shows; `None`
    /// shows the draft. Ctrl+Up walks back, Ctrl+Down forward.
    pub history_pos: Option<usize>,
    /// The input text kept while the history shows an entry; Ctrl+Down at
    /// the end brings it back.
    pub draft: Option<String>,
}

pub const COMMANDS: &[(&str, &str)] = &[
    (":send", "Send the current request"),
    (":cancel", "Cancel the running request"),
    (
        ":watch [seconds]",
        "Repeat the active HTTP request on an interval",
    ),
    (":end", "Finish sending on a client/bidi stream"),
    (
        ":debug [file]",
        "Turn the debug log on or off (errors, warnings, one line per send)",
    ),
    (
        ":env <name>",
        "Switch environment (names listed as you type)",
    ),
    (":envs", "Edit environments"),
    (":newenv", "Create an environment (asks for the name)"),
    (
        ":auth login [name]",
        "Sign in to an HTTP OAuth identity or an MCP server (lists them without a name)",
    ),
    (
        ":auth logout [name]",
        "Remove the OAuth tokens of an identity or an MCP server (lists them without a name)",
    ),
    (":w", "Save the request"),
    (":saveas <name>", "Save the request under a new name"),
    (":wq", "Save and quit"),
    (":q", "Quit (asks when there are unsaved changes)"),
    (":q!", "Quit without saving"),
    (":new", "New HTTP request (Ctrl+N)"),
    (":newgrpc", "New gRPC request (Ctrl+W g)"),
    (":newsse", "New SSE request (Ctrl+W E)"),
    (":newmqtt", "New MQTT request (Ctrl+W M)"),
    (":newws", "New WebSocket request (Ctrl+W y)"),
    (":newmcp", "New MCP request (Ctrl+W a)"),
    (":mcpservers", "Choose an MCP server"),
    (
        ":mcpservers edit",
        "Edit the MCP servers in the config file chosen in Settings (Ctrl+W S)",
    ),
    (
        ":mcpadd <name>",
        "Add an MCP server to the config file chosen in Settings (asks for the URL or command)",
    ),
    (
        ":mcpedit [name]",
        "Edit an MCP server: URL or command, auth, headers, env, TLS, OAuth (the list without a name)",
    ),
    (
        ":mcptools",
        "Discover and choose an MCP tool, resource or prompt",
    ),
    (
        ":mcp restart",
        "Close the kept MCP server sessions; the next call opens a new one",
    ),
    (":method", "Choose the HTTP method"),
    (":bodytype", "Choose the body type of the HTTP request"),
    (":authtype", "Choose the auth type of the request"),
    (":grpcmethod", "Choose the gRPC service and method"),
    (":rescan", "Read the collection from disk again"),
    (
        ":diff [previous|example|history]",
        "Compare the response with a previous response, a saved example or a history entry",
    ),
    (
        ":watchset",
        "Open the watch options: interval, stop conditions and condition expressions",
    ),
    (":problems", "List the local problems of the request"),
    (":comment", "Comment or uncomment the selected lines"),
    (
        ":savesnippet [name]",
        "Save the selected text as a snippet (project or global)",
    ),
    (
        ":saveexample [name]",
        "Save the response on screen as an example of the request",
    ),
    (
        ":examples",
        "List the request's saved examples and show one (:examples delete <name> deletes)",
    ),
    (
        ":folder",
        "Edit the settings of the active request's folder (headers, auth, variables, scripts)",
    ),
    (
        ":import [path]",
        "Import Postman, Insomnia, OpenAPI/Swagger, a .http or HAR file or a Bruno directory, or paste curl",
    ),
    (
        ":curl",
        "Copy the request as curl (secret variables stay {{placeholders}})",
    ),
    (":curl!", "Copy the request as curl including secret values"),
    (":httpfile", "Copy the request as an .http file"),
    (":httpfile!", "Copy the .http file including secret values"),
    (
        ":code <language>",
        "Copy code that sends the request: python, fetch, go, httpie or wget",
    ),
    (":code! <language>", "Copy the code including secret values"),
    (
        ":cookies",
        "Manage the active environment's cookies: delete one or clear all (values masked)",
    ),
    (":cookies clear", "Clear the active environment's cookies"),
    (
        ":cookies delete <number>",
        "Delete one cookie from the active environment",
    ),
    (
        ":run [folder] [--data file]",
        "Run every request of a folder in a run tab (. is the collection root; the data file runs it once per row)",
    ),
    (":history", "Show history"),
    (":clearhistory", "Delete all history entries"),
    (":format", "Pretty-print the JSON body"),
    (
        ":revert",
        "Load the file of the active tab again, dropping its edits",
    ),
    (":edit", "Edit the focused text in $VISUAL or $EDITOR"),
    (":pager", "Show the response text in $PAGER"),
    (
        ":jq [expr]",
        "Filter the response body with a jq expression",
    ),
    (
        ":template",
        "Fill the gRPC message with a template from the schema",
    ),
    (":reload", "Reload the gRPC schema"),
    (
        ":graphqlschema",
        "Reload the GraphQL schema for the HTTP request",
    ),
    (":settings", "Open settings"),
    (
        ":oauth",
        "Edit the HTTP OAuth identities (the file Settings saves to)",
    ),
    (
        ":keymap",
        "Edit your key bindings (the file Settings saves to)",
    ),
    (
        ":theme [name]",
        "Switch theme; :theme new [base] edits a copy and :theme reload reads the theme files again",
    ),
    (
        ":help [section]",
        "Open the help, or the section whose name or text has the text",
    ),
    (
        ":report",
        "Show the last report (import, curl export) again",
    ),
    (":savebody [path]", "Save the response body to a file"),
];

/// A palette command without its arguments (`":auth login [name]"` →
/// `"auth login"`) and whether it needs an argument before it can run.
pub fn command_base(c: &str) -> (&str, bool) {
    let c = c.trim_start_matches(':');
    let end = c.find(['<', '[']).unwrap_or(c.len());
    (c[..end].trim(), c.contains('<'))
}

impl Palette {
    pub fn visible(&self) -> Vec<usize> {
        let input_text = self.input.text();
        let trimmed = input_text.trim();
        if let Some(rest) = trimmed.strip_prefix('@') {
            let mut it = rest.splitn(2, char::is_whitespace);
            let word = it.next().unwrap_or("");
            if let Some(kind) = crate::search::SearchKind::parse_prefix(word) {
                let query = it.next().unwrap_or("").trim().to_lowercase();
                let has_hits = |k: crate::search::SearchKind| {
                    self.items.iter().any(|(item, _, _)| {
                        matches!(item, PaletteItem::SearchHit { kind, .. } if *kind == k)
                    })
                };
                let snippet_hits = has_hits(crate::search::SearchKind::Snippet);
                let history_hits = has_hits(crate::search::SearchKind::History);
                return self
                    .items
                    .iter()
                    .enumerate()
                    .filter_map(|(i, (item, label, detail))| {
                        let ok = match item {
                            PaletteItem::Snippet(_)
                                if kind == crate::search::SearchKind::Snippet && !snippet_hits =>
                            {
                                label.to_lowercase().contains(&query)
                                    || detail.to_lowercase().contains(&query)
                            }
                            PaletteItem::History { .. }
                                if kind == crate::search::SearchKind::History && !history_hits =>
                            {
                                label.to_lowercase().contains(&query)
                                    || detail.to_lowercase().contains(&query)
                            }
                            PaletteItem::SearchHit { kind: k, .. } if *k == kind => true,
                            _ => false,
                        };
                        ok.then_some(i)
                    })
                    .collect();
            }
        }
        let q = self.input.text().to_lowercase();
        let q = q.trim();
        if let Some(cmd) = q.strip_prefix(':') {
            // ":env" and ":env <prefix>" list the matching environments, real
            // ones first; "no environment" comes last.
            if cmd == "env" || cmd.starts_with("env ") {
                let arg = cmd[3..].trim();
                let mut v: Vec<usize> = self
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, (it, _, _))| {
                        matches!(it, PaletteItem::Env(Some(name)) if name.to_lowercase().starts_with(arg))
                    })
                    .map(|(i, _)| i)
                    .collect();
                if arg.is_empty() {
                    v.extend(
                        self.items
                            .iter()
                            .position(|(it, _, _)| *it == PaletteItem::Env(None)),
                    );
                }
                return v;
            }
            // ":theme <text>" lists the themes whose name holds the text.
            if let Some(arg) = cmd.strip_prefix("theme ").map(str::trim)
                && !arg.is_empty()
            {
                return self
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, (it, _, _))| {
                        matches!(it, PaletteItem::Theme(name) if name.to_lowercase().contains(arg))
                    })
                    .map(|(i, _)| i)
                    .collect();
            }
            let word = cmd.split_whitespace().next().unwrap_or("");
            return self
                .items
                .iter()
                .enumerate()
                .filter(|(_, (it, label, _))| {
                    matches!(it, PaletteItem::Command(..)) && label[1..].starts_with(word)
                })
                .map(|(i, _)| i)
                .collect();
        }
        // A page of the help also matches the words of the query in its
        // text; "help:" in the query only narrows the rows to the pages.
        let words = q.trim_start_matches("help:").trim();
        let in_text = |page: usize| {
            !words.is_empty()
                && words
                    .split_whitespace()
                    .all(|w| self.help[page].1.contains(w))
        };
        let mut v: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, (it, label, detail))| match it {
                PaletteItem::History { .. } | PaletteItem::Snippet(_) => false,
                PaletteItem::SearchHit { .. } => !q.is_empty(),
                _ => {
                    q.is_empty()
                        || fuzzy(&label.to_lowercase(), q)
                        || fuzzy(&detail.to_lowercase(), q)
                        || matches!(it, PaletteItem::Help(page) if in_text(*page))
                }
            })
            .map(|(i, _)| i)
            .collect();
        // Rows that hold the typed text as written come before the scattered
        // matches: "rescan" finds :rescan before "Re-send … on an interval".
        // In each class, the actions that do not apply now come after the
        // others. The order of the untouched palette (inert last) comes from
        // open_palette.
        v.sort_by_key(|i| {
            let (_, label, detail) = &self.items[*i];
            (
                !(label.to_lowercase().contains(q) || detail.to_lowercase().contains(q)),
                self.inert.contains(i),
            )
        });
        // The untouched palette highlights its first row, so that row must be
        // harmless: the key list, never an action that sends or deletes.
        if q.is_empty()
            && let Some(pos) = v
                .iter()
                .position(|i| self.items[*i].0 == PaletteItem::Action(crate::keymap::Action::Help))
        {
            let help = v.remove(pos);
            v.insert(0, help);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(input: &str, items: Vec<(PaletteItem, String, String)>) -> Palette {
        Palette {
            input: TextEditor::single(input),
            items,
            sel: 0,
            scroll: 0,
            armed: true,
            inert: Vec::new(),
            help: Vec::new(),
            history_pos: None,
            draft: None,
        }
    }

    #[test]
    fn search_hits_are_not_filtered_by_the_short_label() {
        let item = PaletteItem::SearchHit {
            index: 0,
            kind: crate::search::SearchKind::Body,
        };
        let p = palette(
            "@body foo bar",
            vec![(item, "Body: x: foo".into(), "a.toml:1".into())],
        );
        assert_eq!(p.visible(), vec![0]);
        let item = PaletteItem::SearchHit {
            index: 0,
            kind: crate::search::SearchKind::Body,
        };
        let p = palette(
            "foo bar",
            vec![(item, "Body: x: foo".into(), "a.toml:1".into())],
        );
        assert_eq!(p.visible(), vec![0]);
    }

    #[test]
    fn prefix_search_does_not_duplicate_snippet_or_history_rows() {
        let legacy = PaletteItem::Snippet("body".into());
        let hit = PaletteItem::SearchHit {
            index: 0,
            kind: crate::search::SearchKind::Snippet,
        };
        let p = palette(
            "@snippet foo",
            vec![
                (legacy.clone(), "Snippet: x".into(), "txt".into()),
                (hit, "Snippet: x: foo".into(), "x:1".into()),
            ],
        );
        assert_eq!(p.visible(), vec![1]);
        let p = palette(
            "@snippet",
            vec![(legacy, "Snippet: x".into(), "txt".into())],
        );
        assert_eq!(p.visible(), vec![0]);
    }
}
