//! Modal overlays: palette, help, settings, confirm, prompt, picker, env
//! editor, record editors, import, report.

use crate::editor::TextEditor;
use crate::form::{Cell, ColKind, Column, Table};
use crate::viewer::Viewer;

pub mod env_editor;
mod mcp_editor;
mod palette;
mod settings;
pub mod theme_editor;
pub use env_editor::{BASE_THEME, EnvEditor, EnvFocus};
pub use mcp_editor::*;
pub use palette::*;
pub use settings::*;

/// What to do when a confirm dialog's first button is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmAction {
    /// Undefined variables: 0 = send anyway; with `missing` names, 1 = add
    /// them to the environment editor.
    SendAnyway {
        missing: Vec<String>,
    },
    /// Send although a secret did not load (its `{{name}}` goes out as typed).
    SendMissingSecrets,
    /// First send to a destination that is not in the trust list:
    /// 0 = trust it and continue, 1 = cancel. A run carries the tab, the
    /// request it asks about and the requests already skipped.
    SendNewDestination {
        destination: String,
        run: Option<(u64, String, Vec<String>)>,
    },
    /// Production confirmation: 0 = send, 1 = cancel.
    SendProduction {
        confirmed: bool,
        from_watch: bool,
    },
    /// Production confirmation before a new watch: 0 = start, 1 = cancel.
    StartWatch {
        seconds: u64,
        options: crate::tab::WatchOptions,
    },
    /// Production confirmation before a run tab: 0 = start, 1 = cancel.
    /// `skip` lists the requests the destination check already dropped.
    StartRun {
        tab: u64,
        skip: Vec<String>,
    },
    Delete(String),
    /// Delete several marked paths (one confirm).
    DeleteMany(Vec<String>),
    Quit,
    /// Close tab: button 0 = save, 1 = discard.
    CloseTab(u64),
    /// Close tab with a live request or open session: 0 = close, 1 = keep it.
    CloseTabRunning(u64),
    /// Env editor closing with changes: 0 = save, 1 = discard.
    EnvClose,
    /// A record editor (MCP servers, OAuth identities) closing with
    /// changes: 0 = save, 1 = discard.
    RecordsClose,
    /// The keymap editor closing with changes: 0 = save, 1 = discard.
    KeymapClose,
    /// Prompt or import dialog closing with typed text: 0 = discard,
    /// 1 = keep editing.
    DialogClose,
    ClearHistory,
    /// Load the file of tab `id` again, dropping its edits: 0 = drop,
    /// 1 = keep editing.
    Revert(u64),
    /// Delete the cookie with this number from the active environment's jar.
    DeleteCookie(usize),
    /// Delete every cookie of the active environment.
    ClearCookies,
    /// An MCP server asks for a sign-in: 0 = sign in, then do `after` in `tab`.
    McpLogin {
        server: String,
        tab: u64,
        after: McpAfterLogin,
    },
}

/// What runs again after a sign-in that a failed MCP call started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpAfterLogin {
    Send,
    Tools { open_picker: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptAction {
    NewRequest {
        folder: String,
    },
    NewFolder {
        folder: String,
    },
    Rename(String),
    /// `closing`: the prompt belongs to a quit in progress (see
    /// `App::step_closing`); a cancelled prompt ends that quit.
    SaveAs {
        tab: u64,
        closing: bool,
    },
    SaveBody,
    NewEnv,
    /// The entry itself, not its row: the list can reload under the prompt.
    SaveHistory(Box<sendito_store::history::HistoryEntry>),
    CustomMethod,
    /// A new server for the MCP editor: (name, URL or command).
    McpServer {
        name: String,
    },
    /// The name of the secret that takes the plain value of this field of
    /// the active tab.
    MoveToSecret(crate::tab::Field),
    /// The value of a `$prompt` for the send that asks it.
    SendValue,
    /// Save selected text as a snippet; the input is the name, the choices
    /// are the language and the scope.
    SaveSnippet {
        body: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickAction {
    Env,
    Method,
    GrpcMethod,
    McpServer,
    McpTool,
    MoveTo(String),
    /// Move several marked paths to the folder named by the item detail.
    MoveMany(Vec<String>),
    Choice(crate::tab::Field),
    RequestKind,
    /// Moving the selection shows the theme (not saved); Enter applies and
    /// saves it, Esc goes back to the saved one. `settings`: the picker
    /// was opened from Settings and returns there when it closes.
    Theme {
        settings: bool,
    },
    ThemeSave,
    /// The cookie jar: item i is cookie i + 1; the last item clears all.
    Cookie,
    /// Sign in to (or out of) an OAuth identity or an MCP server.
    Auth {
        login: bool,
    },
    /// Show a saved example of the active request.
    Example,
    /// Pick the source of a response diff: previous, example, history.
    DiffSource,
    /// Pick a saved example to compare with the current response.
    DiffExample,
    /// Pick a history entry to compare with the current response. `entries`
    /// maps item index to (history index, ts, target) so a reload cannot
    /// change the chosen entry.
    DiffHistory {
        entries: Vec<(usize, String, String)>,
    },
    /// The OAuth identity of the request's auth; the last item opens the
    /// OAuth editor with a new identity.
    OAuthIdentity,
    /// A file for the environment editor parked behind the picker: the
    /// `.env` file line when `dotenv`, else the Value of the selected row.
    /// A folder item (`name/`, `../`) opens that folder.
    EnvFile {
        dir: std::path::PathBuf,
        dotenv: bool,
    },
    /// The value of a `$select` for the send that asks it.
    SendValue,
    /// The theme of the environment editor parked behind the picker. Item
    /// 0 is [`env_editor::BASE_THEME`]. Moving the selection shows the
    /// theme; Enter puts it on the Theme line, Esc keeps the line.
    EnvTheme,
    /// The "Copy as" picker of the value window: the item names the format
    /// (`Value`, `jq path`, `JSON Pointer`, `JSON string`, `Base64`). The
    /// window parks behind the picker in `App::parked_report`.
    CopyAs,
    /// A TLS certificate path of Settings (`id`): a folder item (`name/`,
    /// `../`) opens that folder; a file is saved like a typed value.
    SettingFile {
        id: SettingId,
        dir: std::path::PathBuf,
    },
}

impl PickAction {
    /// Whether the items are themes that the selection shows at once.
    pub fn is_theme(&self) -> bool {
        matches!(self, PickAction::Theme { .. } | PickAction::EnvTheme)
    }
}

pub struct Prompt {
    pub title: String,
    pub label: String,
    pub input: TextEditor,
    /// The field's text when the dialog opened: a different text is pending.
    pub initial: String,
    /// Choice rows (e.g. HTTP / gRPC, target folder): (label, options, selected).
    pub choices: Vec<(String, Vec<String>, usize)>,
    /// 0 = input, 1.. = choice rows.
    pub focus: usize,
    pub action: PromptAction,
    pub error: Option<String>,
    /// Information about a pre-filled value (shown until the input changes).
    pub note: Option<String>,
    /// The option list of the focused choice row is open, with this row highlighted.
    pub open: Option<usize>,
}

impl Prompt {
    /// A prompt whose pending state is the text its field was opened with.
    pub fn new(
        title: &str,
        label: &str,
        input: TextEditor,
        choices: Vec<(String, Vec<String>, usize)>,
        action: PromptAction,
    ) -> Self {
        let initial = input.text();
        Self {
            title: title.to_string(),
            label: label.to_string(),
            input,
            initial,
            choices,
            focus: 0,
            action,
            error: None,
            note: None,
            open: None,
        }
    }

    /// The field holds text typed after the dialog opened (closing would drop it).
    pub fn pending(&self) -> bool {
        self.input.text() != self.initial
    }
}

pub struct Picker {
    pub title: String,
    pub items: Vec<String>,
    /// Secondary text shown dimmed after each item.
    pub details: Vec<String>,
    pub filter: TextEditor,
    pub sel: usize,
    pub scroll: usize,
    pub action: PickAction,
}

impl Picker {
    pub fn new(
        title: &str,
        items: Vec<String>,
        details: Vec<String>,
        action: PickAction,
        current: Option<usize>,
    ) -> Self {
        Self {
            title: title.to_string(),
            items,
            details,
            filter: TextEditor::single("").with_placeholder("type to filter"),
            sel: current.unwrap_or(0),
            scroll: 0,
            action,
        }
    }

    /// Indices of items matching the filter.
    pub fn visible(&self) -> Vec<usize> {
        let f = self.filter.text().to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                f.is_empty()
                    || fuzzy(&s.to_lowercase(), &f)
                    || self
                        .details
                        .get(*i)
                        .is_some_and(|d| fuzzy(&d.to_lowercase(), &f))
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn selected(&self) -> Option<usize> {
        self.visible().get(self.sel).copied()
    }

    /// The theme to show while a theme picker is open: its selection, or
    /// `base` for [`env_editor::BASE_THEME`].
    pub fn theme_preview(&self, base: &str) -> Option<String> {
        if !self.action.is_theme() {
            return None;
        }
        self.selected().map(|i| match self.items[i].as_str() {
            env_editor::BASE_THEME => base.to_string(),
            item => item
                .strip_prefix(theme_editor::COPY_THEME)
                .unwrap_or(item)
                .to_string(),
        })
    }
}

/// Subsequence match: all query characters appear in order.
pub fn fuzzy(hay: &str, q: &str) -> bool {
    if hay.contains(q) {
        return true;
    }
    let mut it = hay.chars();
    q.chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| it.any(|h| h == c))
}

pub struct Confirm {
    pub title: String,
    pub message: String,
    pub buttons: Vec<String>,
    pub sel: usize,
    pub action: ConfirmAction,
}

/// What happens to a tab with unsaved changes when Sendito closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabChoice {
    Save,
    Discard,
}

/// The "Close tabs?" dialog: one row per tab with unsaved changes, and the
/// choice for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirtyTabs {
    pub rows: Vec<(u64, TabChoice)>,
    pub sel: usize,
}

impl Confirm {
    /// A question with the focus on its neutral button: the first whose name
    /// starts with cancel, keep, no, back or stay. Without one, the first
    /// button has the focus. `Enter` presses the focused button.
    pub fn new(
        title: impl Into<String>,
        message: impl Into<String>,
        buttons: Vec<String>,
        action: ConfirmAction,
    ) -> Self {
        let sel = buttons
            .iter()
            .position(|b| {
                let b = b.to_lowercase();
                ["cancel", "keep", "no", "back", "stay"]
                    .iter()
                    .any(|p| b.starts_with(p))
            })
            .unwrap_or(0);
        Self {
            title: title.into(),
            message: message.into(),
            buttons,
            sel,
            action,
        }
    }
}

pub struct Report {
    pub title: String,
    pub viewer: Viewer,
    pub value_preview: bool,
    /// The jq path of the value in the parent body (`None` for plain text
    /// and for a full response report).
    pub path: Option<String>,
    /// Text copied with `y`.
    pub copy_text: String,
    /// Already on the clipboard (the button then reads "Copy again").
    pub copied: bool,
    /// Status line message left when the dialog closes (what was done).
    pub close_status: Option<String>,
}

pub struct Import {
    pub input: TextEditor,
    /// The field's text when the dialog opened: a different text is pending.
    pub initial: String,
    pub error: Option<String>,
    /// What the text would import (`false`) or why it cannot (`true`).
    pub preview: Option<(String, bool)>,
    /// The text `preview` describes.
    pub previewed: String,
}

impl Import {
    /// An import dialog whose pending state is the text its field was opened with.
    pub fn new(input: TextEditor) -> Self {
        let initial = input.text();
        Self {
            input,
            initial,
            error: None,
            preview: None,
            previewed: String::new(),
        }
    }

    /// The field holds text typed after the dialog opened (closing would drop it).
    pub fn pending(&self) -> bool {
        self.input.text() != self.initial
    }
}

/// One section of the help: the sidebar group it is under, its sidebar
/// name and its text.
pub struct HelpSection {
    pub group: &'static str,
    pub name: &'static str,
    pub text: String,
}

/// The help (F1): a sidebar of sections in groups and the text of the open
/// one. The search applies to the open section; `Tab` opens the next section.
pub struct Help {
    pub viewer: Viewer,
    pub filter: TextEditor,
    /// The sections in sidebar order; a group heading shows where `group`
    /// changes.
    pub sections: Vec<HelpSection>,
    /// The open section, as an index into `sections`.
    pub sel: usize,
}

impl Help {
    pub fn new(sections: Vec<HelpSection>) -> Self {
        let mut help = Self {
            viewer: Viewer::empty(),
            filter: TextEditor::single("").with_placeholder("(type to search this section)"),
            sections,
            sel: 0,
        };
        help.select(0);
        help
    }

    /// Opens section `i`. The search stays and applies to the new text.
    pub fn select(&mut self, i: usize) {
        let Some(section) = self.sections.get(i) else {
            return;
        };
        self.sel = i;
        self.viewer = crate::tab::wrapped(crate::viewer::Doc::text(&section.text));
        self.viewer.search(&self.filter.text());
    }

    /// Opens the section `d` rows away, wrapping at the ends.
    pub fn step(&mut self, d: isize) {
        let n = self.sections.len() as isize;
        if n > 0 {
            self.select((self.sel as isize + d).rem_euclid(n) as usize);
        }
    }
}

pub enum Overlay {
    Palette(Palette),
    Help(Help),
    Settings(SettingsView),
    Confirm(Confirm),
    DirtyTabs(DirtyTabs),
    ThemeEditor(Box<theme_editor::ThemeEditor>),
    Prompt(Prompt),
    Picker(Picker),
    Env(EnvEditor),
    Records(crate::records::RecordEditor),
    Keymap(crate::keymap_editor::KeymapEditor),
    Import(Import),
    Report(Report),
    Problems(ProblemsView),
    WatchOptions(WatchOptionsView),
}

/// The watch options dialog.
pub struct WatchOptionsView {
    pub interval_idx: usize,
    pub stop_on_error: bool,
    pub stop_on_status_change: bool,
    pub stop_on_body_change: bool,
    pub when: TextEditor,
    pub when_jq: TextEditor,
    pub focus: usize,
    pub error: Option<String>,
}

/// The interval choices of the watch options dialog.
pub const WATCH_INTERVALS: [u64; 6] = [1, 2, 5, 10, 30, 60];

impl WatchOptionsView {
    pub fn new(interval_s: u64, opts: &crate::tab::WatchOptions) -> Self {
        let interval_idx = WATCH_INTERVALS
            .iter()
            .position(|s| *s == interval_s)
            .unwrap_or(2);
        Self {
            interval_idx,
            stop_on_error: opts.stop_on_error,
            stop_on_status_change: opts.stop_on_status_change,
            stop_on_body_change: opts.stop_on_body_change,
            when: TextEditor::single(&opts.when)
                .with_placeholder("status eq 200 · jsonpath $.x eq y · changed"),
            when_jq: TextEditor::single(&opts.when_jq).with_placeholder(".state == \"done\""),
            focus: 0,
            error: None,
        }
    }
}

/// The list of local diagnostics of a tab.
pub struct ProblemsView {
    pub tab_id: u64,
    pub items: Vec<crate::diagnostics::Diagnostic>,
    pub sel: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_confirm_focuses_its_neutral_button() {
        let sel = |buttons: &[&str]| {
            Confirm::new(
                "title",
                "message",
                buttons.iter().map(|b| b.to_string()).collect(),
                ConfirmAction::Quit,
            )
            .sel
        };
        assert_eq!(sel(&["Delete", "Cancel"]), 1);
        assert_eq!(sel(&["Save", "Discard", "Cancel"]), 2);
        assert_eq!(sel(&["Discard", "Keep editing"]), 1);
        assert_eq!(
            sel(&["Quit"]),
            0,
            "without a neutral button the first has the focus"
        );
    }

    #[test]
    fn fuzzy_and_picker() {
        assert!(fuzzy("users/list users", "lsu"));
        assert!(!fuzzy("abc", "abd"));
        let mut p = Picker::new(
            "t",
            vec!["dev".into(), "prod".into()],
            vec![],
            PickAction::Env,
            Some(1),
        );
        assert_eq!(p.selected(), Some(1));
        p.filter.set_text("pr");
        p.sel = 0;
        assert_eq!(p.selected(), Some(1));
    }

    #[test]
    fn env_editor_roundtrip() {
        use sendito_store::env::{EnvFile, EnvVar, VarSource};
        let mut env = EnvFile::new("dev");
        env.set(EnvVar {
            name: "a".into(),
            source: VarSource::Plain("1".into()),
        });
        env.set(EnvVar {
            name: "b".into(),
            source: VarSource::Local { key: None },
        });
        env.set(EnvVar {
            name: "c".into(),
            source: VarSource::Keychain {
                key: Some("k".into()),
            },
        });
        env.set(EnvVar {
            name: "d".into(),
            source: VarSource::File { path: "f".into() },
        });
        env.set(EnvVar {
            name: "e".into(),
            source: VarSource::Dotenv {
                key: Some("API_TOKEN".into()),
            },
        });
        env.set(EnvVar {
            name: "g".into(),
            source: VarSource::Dotenv { key: None },
        });
        let mut ed = EnvEditor::default();
        ed.load(&env, |_| None);
        // A secret value is typed in the Value column, masked.
        if let Cell::Text(e) = &mut ed.table.rows[1].cells[2] {
            assert!(e.mask);
            e.set_text("s3cret");
        }
        // A keychain key is the Value of the "keychain key" type.
        assert_eq!(ed.table.rows[2].cells[1].choice(), env_editor::KEYCHAIN_KEY);
        assert_eq!(ed.table.rows[2].cells[2].text(), "k");
        let (back, secrets) = ed.to_env("dev");
        assert_eq!(back, env);
        assert_eq!(secrets, vec![("b".to_string(), "s3cret".to_string())]);
        // A secret typed under one type is cleared when it becomes text.
        if let Cell::Choice(c) = &mut ed.table.rows[1].cells[1] {
            *c = env_editor::TEXT;
        }
        ed.refresh(|_| None);
        assert_eq!(ed.table.rows[1].cells[2].text(), "");
    }

    #[test]
    fn env_command_lists_real_environments_first() {
        let mut items: Vec<(PaletteItem, String, String)> = COMMANDS
            .iter()
            .map(|(c, d)| (PaletteItem::Command(c, d), c.to_string(), d.to_string()))
            .collect();
        items.push((
            PaletteItem::Env(None),
            "No environment".into(),
            String::new(),
        ));
        items.push((
            PaletteItem::Env(Some("local".into())),
            "local".into(),
            String::new(),
        ));
        let p = Palette {
            input: TextEditor::single(":env"),
            items,
            sel: 0,
            scroll: 0,
            armed: true,
            inert: Vec::new(),
            help: Vec::new(),
            history_pos: None,
            draft: None,
        };
        let v: Vec<PaletteItem> = p.visible().iter().map(|i| p.items[*i].0.clone()).collect();
        assert_eq!(
            v,
            vec![
                PaletteItem::Env(Some("local".into())),
                PaletteItem::Env(None)
            ]
        );
    }

    #[test]
    fn palette_filters() {
        let p = Palette {
            input: TextEditor::single(":en"),
            items: COMMANDS
                .iter()
                .map(|(c, d)| (PaletteItem::Command(c, d), c.to_string(), d.to_string()))
                .collect(),
            sel: 0,
            scroll: 0,
            armed: true,
            inert: Vec::new(),
            help: Vec::new(),
            history_pos: None,
            draft: None,
        };
        let v = p.visible();
        assert!(v.len() >= 2);
    }

    #[test]
    fn inert_rows_come_last() {
        let item = |a, label: &str| (PaletteItem::Action(a), label.to_string(), String::new());
        let mut p = Palette {
            input: TextEditor::single(""),
            items: vec![
                item(crate::keymap::Action::Send, "send"),
                item(crate::keymap::Action::Save, "save"),
                item(crate::keymap::Action::Help, "help"),
            ],
            sel: 0,
            scroll: 0,
            armed: true,
            inert: vec![0],
            history_pos: None,
            draft: None,
            help: Vec::new(),
        };
        let labels = |p: &Palette| -> Vec<String> {
            p.visible().iter().map(|i| p.items[*i].1.clone()).collect()
        };
        // Untouched: the help first, the inert action last.
        assert_eq!(labels(&p), ["help", "save", "send"]);
        // A query keeps that order: the inert action stays after the others
        // that match as written.
        p.input = TextEditor::single("e");
        assert_eq!(labels(&p), ["save", "help", "send"]);
        // A scattered match comes after a row that holds the text, even an
        // inert one.
        p.input = TextEditor::single("se");
        assert_eq!(labels(&p), ["send", "save"]);
    }

    #[test]
    fn help_rows_match_the_text_of_the_page() {
        let item = |page, label: &str| (PaletteItem::Help(page), label.to_string(), String::new());
        let p = Palette {
            input: TextEditor::single("gamma"),
            items: vec![item(0, "Help: X"), item(1, "Help: Y")],
            sel: 0,
            scroll: 0,
            armed: true,
            inert: Vec::new(),
            history_pos: None,
            draft: None,
            help: vec![
                ("X".to_owned(), "alpha beta".to_owned()),
                ("Y".to_owned(), "beta gamma".to_owned()),
            ],
        };
        let rows: Vec<String> = p.visible().iter().map(|i| p.items[*i].1.clone()).collect();
        assert_eq!(rows, ["Help: Y"]);
    }

    #[test]
    fn commands_match_without_colon() {
        let mut items: Vec<(PaletteItem, String, String)> = vec![(
            PaletteItem::Action(crate::keymap::Action::Help),
            "Open the help: guide, tutorials, keys and functions".into(),
            "F1".into(),
        )];
        items.extend(
            COMMANDS
                .iter()
                .map(|(c, d)| (PaletteItem::Command(c, d), c.to_string(), d.to_string())),
        );
        let mut p = Palette {
            input: TextEditor::single("cookie"),
            items,
            sel: 0,
            scroll: 0,
            armed: true,
            inert: Vec::new(),
            help: Vec::new(),
            history_pos: None,
            draft: None,
        };
        let v: Vec<&str> = p.visible().iter().map(|i| p.items[*i].1.as_str()).collect();
        assert!(v.contains(&":cookies"), "{v:?}");
        // The untouched palette still starts with the key list.
        p.input = TextEditor::single("");
        assert_eq!(p.visible().first(), Some(&0));
    }

    #[test]
    fn command_words() {
        assert_eq!(command_base(":saveas <name>"), ("saveas", true));
        assert_eq!(command_base(":theme [name]"), ("theme", false));
        assert_eq!(command_base(":auth login [name]"), ("auth login", false));
        assert_eq!(
            command_base(":cookies delete <number>"),
            ("cookies delete", true)
        );
        assert_eq!(command_base(":send"), ("send", false));
    }
}
