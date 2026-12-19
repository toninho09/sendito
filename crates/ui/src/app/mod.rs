//! Application state and input handling.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use sendito_core::complete::FieldNode;
use sendito_core::model::*;
use sendito_core::vars::{Scope, VarValue};
use sendito_pipeline::human_size;
use sendito_store::collection::{name_of, parent_rel};
use sendito_store::env::COLLECTION_ENV;
use sendito_store::history::HistoryEntry;
use sendito_store::session::{Layout, Session, SessionTab};
use tokio::sync::mpsc;

use crate::complete::{CompleteKind, Completion};
use crate::editor::{Clipboard, Outcome, Pos, TextEditor, VimMode};
use crate::form::TableOutcome;
use crate::keymap::{Action, Chord, Ctx, Keymap, Lookup};
use crate::overlay::*;
use crate::runner::{
    self, Control, GrpcControl, GrpcUpdate, HttpOutcome, Project, RunCtx, SchemaCache, WsControl,
    WsUpdate,
};
use crate::tab::{Field, Kind, QueryBar, QueryMode, Response, Running, Summary, Tab, Watch};
use crate::theme::Theme;
use crate::tree::{RowKind, TreeState};
use crate::viewer::{Doc, ViewMode, Viewer};

mod actions;
mod ask;
mod commands;
mod completion;
mod destination;
mod diagnostics;
mod dialogs;
mod diff;
mod env;
mod examples;
mod external;
mod external_changes;
mod folders;
mod help;
pub use help::cli_help;
mod hints;
mod history;
mod import_export;
mod ingest;
mod keys;
mod mcp;
mod menu;
mod mouse;
mod mqtt;
mod overlay_keys;
mod profiles;
mod query;
mod run_tab;
mod schema;
mod search;
mod send;
mod settings;
mod snippets;
mod sse;
mod text;
mod theme_editor;
mod tree_ops;
mod visited;
mod watch;

pub use folders::folder_label;
pub(crate) use history::history_window_start;
pub use settings::*;
pub use text::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Filter,
    /// URL bar part: HTTP 0 method, 1 URL, 2 send · gRPC 0 target, 1 method, 2 send.
    Bar(usize),
    ReqTabs,
    ReqBody,
    RespTabs,
    RespBody,
    /// The query bar (jq filter or search) above the response view.
    RespQuery,
}

impl Focus {
    /// The URL bar or the request pane has the focus.
    pub fn in_request(self) -> bool {
        matches!(self, Focus::Bar(_) | Focus::ReqTabs | Focus::ReqBody)
    }

    /// The response pane or its query bar has the focus.
    pub fn in_response(self) -> bool {
        matches!(self, Focus::RespTabs | Focus::RespBody | Focus::RespQuery)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarMode {
    Tree,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Ok,
    Warn,
    Error,
}

/// Clickable regions registered while drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    Tab(usize),
    TabClose(usize),
    NewTab,
    EnvSelector,
    HelpButton,
    /// The `Ctrl+P menu` key cap of the top bar.
    MenuButton,
    /// The `Ctrl+Q quit` key cap of the top bar.
    QuitButton,
    /// The thumb of a scrollbar of the main view.
    ScrollThumb(ScrollId),
    /// The track of that scrollbar, outside the thumb.
    ScrollTrack(ScrollId),
    SidebarMode(SidebarMode),
    SidebarArea,
    TreeRow(usize),
    TreeFilter,
    HistoryRow(usize),
    /// A recent request on the start screen.
    RecentRow(usize),
    /// A favorite on the start screen: the request path.
    FavoriteRow(String),
    Bar(usize),
    ReqTab(usize),
    ReqField(usize),
    /// The JSON error in the body editor's status (0-based line and column).
    JsonError {
        line: usize,
        col: usize,
    },
    /// A Lua script error line in the response: the script origin ("request"
    /// or a folder name), the Scripts section (3 = Lua pre, 4 = Lua post)
    /// and the 1-based line in the editor.
    ScriptError {
        origin: String,
        section: usize,
        line: usize,
    },
    /// The problems indicator in the request pane border.
    Problems,
    /// One option of a choice field drawn as chips (the body type).
    ChoiceOption {
        field: usize,
        index: usize,
    },
    TableCell {
        field: usize,
        row: usize,
        col: usize,
    },
    TableToggle {
        field: usize,
        row: usize,
    },
    TableDelete {
        field: usize,
        row: usize,
    },
    TextArea {
        field: usize,
    },
    RespTab(usize),
    RespView,
    /// The query bar above the response view.
    RespQuery,
    /// A row of the stream message list.
    StreamMsg(usize),
    ViewMode(ViewMode),
    RespAction(RespAction),
    SidebarBorder,
    SplitBorder,
    Overlay(OverlayHit),
    /// A row of the completion popup.
    CompleteItem(usize),
    /// A key of the Ctrl+W menu or a row of the context menu, or (`None`) the
    /// rest of its box.
    Menu(Option<crate::keymap::Action>),
}

/// A row of the menu of the right button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRow {
    /// The title of a group of the global commands.
    Group(&'static str),
    /// A command with the label of its row.
    Command(Action, &'static str),
}

/// The menu of the right button: the commands of the pane or of the dialog
/// under the pointer, listed at the pointer. `ctx` is the keymap context of
/// the rows; `Ctx::Dialog` marks the menu of a dialog. `sel` is the index in
/// `rows` of the selected command.
#[derive(Debug, Clone)]
pub struct ContextMenu {
    pub at: (u16, u16),
    pub ctx: Ctx,
    pub title: String,
    pub rows: Vec<MenuRow>,
    pub sel: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RespAction {
    Copy,
    Save,
    Wrap,
    Cancel,
    SendMessage,
    EndStream,
    Template,
    Format,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayHit {
    ThemeName,
    ThemeColor(usize),
    Item(usize),
    Button(usize),
    Input,
    Choice(usize),
    /// The value chip of a settings row (clicking it cycles the value).
    Value(usize),
    /// An entry of an open prompt option list, by its position in the list.
    PromptOption(usize),
    EnvTab(usize),
    EnvCell {
        row: usize,
        col: usize,
    },
    EnvDelete(usize),
    /// The `.env` file line of the environment editor.
    EnvDotenv,
    /// The Theme line of the environment editor.
    EnvTheme,
    /// The Production line of the environment editor.
    EnvProduction,
    /// An entry of a record editor's list; the last is the "new" row.
    RecList(usize),
    /// A form field of a record editor, by its index in `visible()`.
    RecField(usize),
    /// A table cell of a record editor's form field.
    RecCell {
        field: usize,
        row: usize,
        col: usize,
    },
    /// The ✕ of a table row of a record editor's form field.
    RecDelete {
        field: usize,
        row: usize,
    },
    /// A button of a record editor (see `records::buttons`).
    RecButton(usize),
    /// A tab of the keymap editor.
    KeyTab(usize),
    /// An action of the keymap editor, by its position among the actions.
    KeyRow(usize),
    /// A button of the keymap editor (see `keymap_editor::BUTTONS`).
    KeyButton(usize),
    /// Dead space inside a dialog frame; clicking it does nothing.
    Dialog,
    /// The text area of the value window (the report dialog).
    ReportView,
    /// A row of the "Close tabs?" dialog, by its index.
    DirtyRow(usize),
    /// The `save` or `discard` choice of a row of the "Close tabs?" dialog.
    DirtyChoice {
        row: usize,
        choice: TabChoice,
    },
    Outside,
}

/// A quit in progress: the rows of the "Close tabs?" dialog, and how many
/// are handled. A row whose tab has no file waits for the "Save request"
/// prompt; when that prompt is accepted the quit continues from `done`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closing {
    pub rows: Vec<(u64, TabChoice)>,
    pub done: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drag {
    Sidebar,
    Split,
    Tree {
        rel: String,
        start: (u16, u16),
        active: bool,
    },
    Text {
        field: Option<usize>,
        bar: bool,
    },
    /// A scrollbar thumb: `grab` is the row of the thumb under the pointer.
    Scroll {
        id: ScrollId,
        grab: u16,
    },
    /// A text selection drag in a viewer: the response pane, or the value
    /// window (`report`). `rect` is the viewer area the drag started in.
    Viewer {
        report: bool,
        rect: Rect,
    },
}

/// A scrollbar of the main view that the mouse drags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollId {
    Tree,
    Response,
}

/// Where a frame drew a scrollbar: the bordered area, the position of the
/// view in the content, the length of the content and the rows of the view.
#[derive(Debug, Clone, Copy)]
pub struct ScrollBar {
    pub outer: Rect,
    pub id: ScrollId,
    pub pos: usize,
    pub len: usize,
    pub view: usize,
}

/// The thumb of the scrollbar of `outer`: its row on the track and its
/// height. None when the content fits the view.
pub fn thumb(outer: Rect, pos: usize, len: usize, view: usize) -> Option<(usize, usize)> {
    if outer.height < 4 || len <= view || view == 0 {
        return None;
    }
    let track = (outer.height - 2) as usize;
    let size = (track * view / len).clamp(1, track);
    let max_pos = len - view;
    let off = (pos.min(max_pos) * (track - size) + max_pos / 2)
        .checked_div(max_pos)
        .unwrap_or(0);
    Some((off, size))
}

/// The position in the content that puts the thumb at `off` on the track.
/// At the end of the track the position is `usize::MAX`: the caller cuts it
/// to the last row of its content.
pub fn scroll_pos(outer: Rect, off: usize, len: usize, view: usize) -> usize {
    let Some((_, size)) = thumb(outer, 0, len, view) else {
        return 0;
    };
    let track = (outer.height - 2) as usize;
    let run = track - size;
    let max_pos = len.saturating_sub(view);
    if run == 0 {
        return usize::MAX;
    }
    if off >= run {
        return usize::MAX;
    }
    (off * max_pos + run / 2) / run
}

pub enum AppMsg {
    /// Progress of the folder run of a run tab.
    Run {
        tab: u64,
        event: Box<sendito_pipeline::suite::Event>,
    },
    /// The folder run of a run tab ended.
    RunDone {
        tab: u64,
    },
    Http {
        tab: u64,
        outcome: Box<HttpOutcome>,
    },
    Grpc {
        tab: u64,
        update: GrpcUpdate,
    },
    Ws {
        tab: u64,
        update: runner::WsUpdate,
    },
    Sse {
        tab: u64,
        update: runner::SseUpdate,
        ack: tokio::sync::oneshot::Sender<()>,
    },
    Mqtt {
        tab: u64,
        update: runner::MqttUpdate,
        ack: tokio::sync::oneshot::Sender<()>,
    },
    Mcp {
        tab: u64,
        update: runner::McpUpdate,
    },
    OAuthUrl {
        job: u64,
        url: String,
    },
    OAuthDone {
        job: u64,
        result: Result<String, String>,
    },
    Cookies {
        job: u64,
        result: Result<CookiesOutcome, String>,
    },
    /// The execution profiles loaded from disk.
    Profiles(Vec<sendito_store::profile::ProfileEntry>),
    /// Full-text search results for the palette.
    Search {
        seq: u64,
        hits: Vec<crate::search::SearchHit>,
        index: Option<std::sync::Arc<crate::search::SearchIndex>>,
    },
    /// The result of the record editor's connection test: the number of
    /// tools, or why the listing failed.
    McpTest {
        server: String,
        result: Result<usize, String>,
    },
    McpTools {
        job: u64,
        tab: u64,
        server: String,
        /// Open the picker; a false value only fills the tab's tool list
        /// (completion pulls it in the background).
        open_picker: bool,
        result: Result<sendito_pipeline::mcp::Catalog, String>,
        /// The server needs an OAuth sign-in.
        needs_login: bool,
    },
    Schema {
        tab: u64,
        job: u64,
        result: Result<Vec<sendito_pipeline::grpc::ServiceInfo>, String>,
        open_picker: bool,
        template: Option<String>,
    },
    GraphqlSchema {
        tab: u64,
        job: u64,
        source: String,
        result: Result<sendito_pipeline::http::graphql::GraphqlSchema, String>,
    },
    History(Vec<HistoryEntry>),
    Scope {
        /// The scope, its errors and the names whose value did not load.
        result: Box<(Scope, Vec<String>, Vec<String>)>,
        then: ScopeThen,
        /// "Send anyway" was chosen in the "Secrets not loaded" or
        /// "Functions not resolved" dialog.
        secrets_ok: bool,
        /// The unresolved names the user accepted before the values loaded.
        accepted: Vec<String>,
    },
}

/// How long a note or a confirmation stays in the footer.
const NOTE_TTL: Duration = Duration::from_secs(10);

/// The last row of the cookie jar picker.
const CLEAR_COOKIES: &str = "Clear all cookies";
/// The palette keeps at most this many commands in its history.
const COMMAND_HISTORY_MAX: usize = 100;

/// Outcome of a `:cookies` command, produced off the UI thread (the jar is
/// guarded by a cross-process lock).
pub enum CookiesOutcome {
    List(Vec<String>),
    Done(&'static str),
}

/// What to do once a full scope (with secrets) is ready.
pub enum ScopeThen {
    Sse {
        tab: u64,
        req: Box<SseRequest>,
        name: String,
        path: Option<String>,
    },
    Http {
        tab: u64,
        req: Box<HttpRequest>,
        name: String,
        path: Option<String>,
        from_watch: bool,
        production_allowed: bool,
    },
    Grpc {
        tab: u64,
        req: Box<GrpcRequest>,
        name: String,
        path: Option<String>,
    },
    Ws {
        tab: u64,
        req: Box<WebSocketRequest>,
        name: String,
        path: Option<String>,
    },
    Mqtt {
        tab: u64,
        req: Box<MqttRequest>,
        name: String,
        path: Option<String>,
    },
    Mcp {
        tab: u64,
        req: Box<McpRequest>,
        name: String,
        path: Option<String>,
    },
}

impl ScopeThen {
    /// The tab and the request this send is for.
    fn request(&self) -> (u64, Request) {
        match self {
            ScopeThen::Http { tab, req, .. } => (*tab, Request::Http((**req).clone())),
            ScopeThen::Grpc { tab, req, .. } => (*tab, Request::Grpc((**req).clone())),
            ScopeThen::Sse { tab, req, .. } => (*tab, Request::Sse((**req).clone())),
            ScopeThen::Ws { tab, req, .. } => (*tab, Request::Ws((**req).clone())),
            ScopeThen::Mqtt { tab, req, .. } => (*tab, Request::Mqtt((**req).clone())),
            ScopeThen::Mcp { tab, req, .. } => (*tab, Request::Mcp((**req).clone())),
        }
    }
}

/// Rectangles from the last frame, used for mouse handling.
#[derive(Debug, Clone, Default)]
pub struct Areas {
    pub sidebar: Rect,
    pub tree: Rect,
    pub main: Rect,
    pub request: Rect,
    pub req_body: Rect,
    pub response: Rect,
    pub resp_body: Rect,
    pub field_rects: Vec<Rect>,
    pub bar_url: Rect,
    /// Where the focused editor's cursor was drawn last frame.
    pub caret: Option<(u16, u16)>,
}

pub struct App {
    pub project: Project,
    pub theme: Theme,
    /// The name of the theme in use: `[ui] theme`, the active environment's
    /// theme or the last one chosen. A theme picker's preview does not
    /// change it, so Esc comes back to it.
    pub theme_name: String,
    /// The theme of the active environment (the file's `theme` key), when it
    /// names a known theme. The top bar shows the environment as a solid chip.
    pub env_theme: Option<String>,
    /// The theme of the environment editor's Theme line, shown while that
    /// line has the focus (`App::preview_env_theme`).
    env_preview: Option<String>,
    /// Built-in and user themes.
    pub themes: crate::theme::Registry,
    pub icons: crate::icons::Icons,
    /// Advances while a request runs (spinners); stays 0 in tests.
    pub anim_frame: u64,
    /// Where the mouse pointer is, for hover highlights.
    pub hover: Option<(u16, u16)>,
    pub keymap: Keymap,
    pub vim: bool,
    pub tree: TreeState,
    pub sidebar_mode: SidebarMode,
    pub history: Option<Vec<HistoryEntry>>,
    /// Execution profile samples of the collection, oldest first.
    pub profiles: Vec<sendito_store::profile::ProfileEntry>,
    /// Full-text search state of the palette.
    pub search_hits: Vec<crate::search::SearchHit>,
    /// The texts the palette ran (a `:command` or the text that picked a
    /// row), oldest first. Memory only: it dies with the process.
    pub command_history: Vec<String>,
    search_index: Option<std::sync::Arc<crate::search::SearchIndex>>,
    search_seq: u64,
    search_due: Option<Instant>,
    search_query: String,
    search_job: Option<tokio::task::JoinHandle<()>>,
    pub history_sel: usize,
    pub history_scroll: usize,
    pub history_filter: TextEditor,
    /// Whether the next draw should scroll `history_sel` into view; the wheel
    /// disarms it to allow free browsing (same idea as `TreeState::follow`).
    pub history_follow: bool,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub focus: Focus,
    pub layout: Layout,
    pub zoom: bool,
    pub active_env: Option<String>,
    /// The active environment is marked production.
    pub active_env_production: bool,
    pub env_list: Vec<String>,
    pub runtime: BTreeMap<String, VarValue>,
    pub names: Scope,
    /// The settings of every folder that has a `folder.toml`, by folder path.
    pub folders: BTreeMap<String, FolderSettings>,
    pub clipboard: Clipboard,
    /// A request ran for `[ui] bell_after_s`: the event loop rings the
    /// terminal bell and clears the flag.
    pub bell: bool,
    pub pending: Vec<Chord>,
    pub overlay: Option<Overlay>,
    /// The menu of the right button; not an overlay: it does not dim or block.
    pub menu: Option<ContextMenu>,
    /// Inline completion popup; not an overlay: it does not dim or block.
    pub complete: Option<crate::complete::Completion>,
    pub status: Option<(String, StatusKind, Instant)>,
    /// How long the jq bar waits after the last key before the filter runs
    /// (`crate::tab::JQ_DEBOUNCE`; zero runs it at each key).
    pub jq_debounce: Duration,
    /// Home directory, shown as `~` in paths.
    pub home: Option<PathBuf>,
    /// Where the last frame put the terminal cursor (None: hidden).
    pub last_cursor: Option<(u16, u16)>,
    pub rt: tokio::runtime::Handle,
    /// The clock of the interface, read at each draw; tests set it to a
    /// fixed time.
    pub now: fn() -> time::OffsetDateTime,
    pub tx: mpsc::UnboundedSender<AppMsg>,
    pub rx: mpsc::UnboundedReceiver<AppMsg>,
    /// The tabs the user visited, newest last, and where in that list the
    /// active tab is (for `Alt+Left` and `Alt+Right`).
    pub visited: Vec<u64>,
    pub visited_at: usize,
    /// A quit that waits for a "Save request" prompt.
    pub closing: Option<Closing>,
    pub hits: Vec<(Rect, Hit)>,
    /// The scrollbars of the last frame, for the mouse.
    pub scroll_bars: Vec<ScrollBar>,
    pub areas: Areas,
    pub drag: Option<Drag>,
    pub drop_target: Option<String>,
    pub last_click: Option<(Instant, u16, u16)>,
    pub quit: bool,
    pub session_dirty: bool,
    pub last_session_save: Instant,
    pub next_id: u64,
    pub schemas: SchemaCache,
    pub graphql_schemas: runner::GraphqlSchemaCache,
    schema_job: Option<(u64, tokio::task::JoinHandle<()>)>,
    schema_seq: u64,
    mcp_discovery: Option<(u64, tokio::task::JoinHandle<()>)>,
    mcp_discovery_seq: u64,
    oauth_login: Option<(u64, tokio::task::JoinHandle<()>)>,
    oauth_login_seq: u64,
    /// What to do when the running MCP sign-in succeeds.
    oauth_then: Option<McpLoginThen>,
    cookies_job: Option<(u64, tokio::task::JoinHandle<()>)>,
    cookies_job_seq: u64,
    pub filter: TextEditor,
    /// A program to run outside the UI (`:edit`, `:pager`); the event loop
    /// takes it.
    pub external: Option<crate::external::External>,
    pub size: (u16, u16),
    pub parked_env: Option<EnvEditor>,
    /// Set by "Send anyway" in the "Secrets not loaded" dialog, for the next
    /// send only.
    secrets_ok: bool,
    /// A production confirmation was just accepted for the next send.
    production_ok: bool,
    /// A send that waits for the answer of the destination dialog, with its
    /// scope ready.
    held_send: Option<destination::HeldSend>,
    /// The `$prompt` / `$select` questions of a send, while they are asked.
    asks: Option<ask::Asks>,
    /// The answers of the last questions, for the next send of that tab only.
    answers: Option<(u64, ask::Answers)>,
    /// The last value of each `$prompt` / `$select` label (not secrets),
    /// saved in the session.
    prompt_values: BTreeMap<String, String>,
    /// The MCP server sessions kept between calls (`[mcp] idle_timeout_s`).
    pub mcp_pool: sendito_pipeline::mcp::Pool,
    /// The stamp of the Lua catalog files and when `tick` last read it.
    lua_stamp: (u64, Instant),
    /// The stamps of the files another program may write (request files,
    /// config, themes) and when `tick` last read them.
    pub stamps: (sendito_store::watch::Stamps, Instant),
    /// Credentials typed as plain text show as typed although Hide plain
    /// secrets is on (`Ctrl+W *`).
    pub reveal_secrets: bool,
    /// A record editor (MCP servers, OAuth) parked behind its save/discard
    /// confirmation.
    pub parked_records: Option<crate::records::RecordEditor>,
    /// The keymap editor kept behind its "unsaved changes" dialog.
    pub parked_keymap: Option<crate::keymap_editor::KeymapEditor>,
    /// The config file settings are saved to (the settings dialog chooses).
    pub config_scope: ConfigScope,
    /// The prompt or import dialog parked behind its discard confirmation.
    pub parked_dialog: Option<Overlay>,
    /// The value window parked behind its "Copy as" picker.
    pub parked_report: Option<Report>,
    /// The last report dialog (title, text), reopened by :report.
    pub last_report: Option<(String, String)>,
    pub cursor: Option<(u16, u16)>,
}

/// `NO_COLOR` is set (and not empty): no colors at all.
pub fn no_color() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty())
}

fn vim_label(e: &TextEditor) -> VimMode {
    e.vim
}

/// The follow-up of an MCP sign-in.
struct McpLoginThen {
    server: String,
    /// The server had no auth table: write `type = "oauth"` on success.
    write_auth: bool,
    /// The request to run again (tab id and what to run).
    retry: Option<(u64, McpAfterLogin)>,
}

impl App {
    pub fn new(project: Project, session: Session, rt: tokio::runtime::Handle) -> Self {
        let mut session = session;
        if !project.config.ui.reopen_tabs {
            // The layout stays; the tabs and the active tab do not.
            session.tabs.clear();
            session.active_tab = 0;
        }
        let mut warnings = project.warnings.clone();
        let (keymap, kw) = Keymap::defaults().with_overrides(&project.config.keymap);
        warnings.extend(kw);
        let (files, file_warnings) = sendito_store::themes::discover(&project.theme_dirs);
        let themes = crate::theme::Registry::from_files(files, file_warnings);
        warnings.extend(themes.warnings.iter().cloned());
        let theme_name = &project.config.ui.theme;
        if !themes.is_known(theme_name) {
            warnings.push(format!("unknown theme \"{theme_name}\"; using auto"));
        } else if !themes.notes(theme_name).is_empty() {
            warnings.push(format!(
                "theme {theme_name}: {}",
                themes.notes(theme_name).join("; ")
            ));
        }
        let theme = if no_color() {
            Theme::mono()
        } else {
            themes.theme(theme_name)
        };
        let vim = project.config.ui.vim_mode;
        let root = project
            .coll
            .scan()
            .unwrap_or_else(|_| sendito_store::Folder {
                name: project.name.clone(),
                rel: String::new(),
                folders: vec![],
                requests: vec![],
            });
        let tree = TreeState::new(root, session.expanded.clone(), session.favorites.clone());
        let env_list = project.envs.list();
        let active_env = session.active_env.clone().filter(|e| env_list.contains(e));
        let active_env_production = active_env
            .as_deref()
            .is_some_and(|e| project.envs.is_production(e));
        let runtime: BTreeMap<String, VarValue> = session
            .runtime_vars
            .iter()
            .map(|(k, v)| (k.clone(), VarValue::plain(v.clone())))
            .collect();
        let names = runner::names_scope(&project.envs, active_env.as_deref(), &runtime);
        let lua_stamp = (
            sendito_store::lua_lib::stamp(&project.envs.lua_dirs),
            Instant::now(),
        );
        let stamps = (external_changes::watch_stamps(&project), Instant::now());
        let (tx, rx) = mpsc::unbounded_channel();
        let icons = crate::icons::Icons::by_name(&project.config.ui.icons);
        let mut app = App {
            theme_name: project.config.ui.theme.clone(),
            env_theme: None,
            env_preview: None,
            project,
            theme,
            themes,
            icons,
            anim_frame: 0,
            hover: None,
            keymap,
            vim,
            tree,
            sidebar_mode: SidebarMode::Tree,
            history: None,
            profiles: Vec::new(),
            search_hits: Vec::new(),
            command_history: Vec::new(),
            search_index: None,
            search_seq: 0,
            search_due: None,
            search_query: String::new(),
            search_job: None,
            history_sel: 0,
            history_scroll: 0,
            history_filter: TextEditor::single("").with_placeholder("filter history"),
            history_follow: true,
            tabs: Vec::new(),
            active: 0,
            focus: Focus::Sidebar,
            layout: session.layout.clone(),
            zoom: false,
            active_env_production,
            active_env,
            env_list,
            runtime,
            names,
            folders: BTreeMap::new(),
            clipboard: Clipboard::default(),
            bell: false,
            pending: Vec::new(),
            overlay: None,
            menu: None,
            status: None,
            jq_debounce: crate::tab::JQ_DEBOUNCE,
            home: std::env::var_os("HOME").map(PathBuf::from),
            last_cursor: None,
            rt,
            now: time::OffsetDateTime::now_utc,
            tx,
            rx,
            visited: Vec::new(),
            visited_at: 0,
            closing: None,
            hits: Vec::new(),
            scroll_bars: Vec::new(),
            areas: Areas::default(),
            drag: None,
            drop_target: None,
            last_click: None,
            quit: false,
            session_dirty: false,
            last_session_save: Instant::now(),
            next_id: 1,
            schemas: SchemaCache::default(),
            graphql_schemas: runner::GraphqlSchemaCache::default(),
            schema_job: None,
            schema_seq: 0,
            mcp_discovery: None,
            mcp_discovery_seq: 0,
            oauth_login: None,
            oauth_login_seq: 0,
            oauth_then: None,
            cookies_job: None,
            cookies_job_seq: 0,
            filter: TextEditor::single("").with_placeholder("filter…"),
            external: None,
            size: (80, 24),
            parked_env: None,
            secrets_ok: false,
            production_ok: false,
            held_send: None,
            asks: None,
            answers: None,
            prompt_values: session.prompt_values.clone(),
            lua_stamp,
            stamps,
            mcp_pool: Default::default(),
            reveal_secrets: false,
            parked_records: None,
            parked_keymap: None,
            config_scope: session.config_scope,
            parked_dialog: None,
            parked_report: None,
            last_report: None,
            cursor: None,
            complete: None,
        };
        warnings.extend(app.apply_env_theme());
        app.load_folders();
        app.restore_tabs(&session);
        if app.project.config.history.enabled {
            app.load_history();
            app.load_profiles();
        }
        if app.tabs.is_empty() {
            app.focus = Focus::Sidebar;
        }
        if !warnings.is_empty() {
            app.set_status(warnings.join(" · "), StatusKind::Warn);
        }
        app
    }

    fn restore_tabs(&mut self, s: &Session) {
        for t in &s.tabs {
            let before = self.tabs.len();
            self.restore_tab(t);
            if self.tabs.len() > before
                && let Some(tab) = self.tabs.last_mut()
            {
                tab.pinned = t.pinned;
            }
        }
        self.set_active(s.active_tab.min(self.tabs.len().saturating_sub(1)));
        if !self.tabs.is_empty() {
            self.focus = self.top_bar_focus();
        }
    }

    /// Opens the tab of one session entry; a request that cannot load adds no tab.
    fn restore_tab(&mut self, t: &SessionTab) {
        if let Some(rel) = &t.folder {
            self.restore_folder_tab(rel, t.draft.as_deref());
            return;
        }
        let saved = t.path.as_ref().and_then(|p| self.project.coll.load(p).ok());
        let draft = t
            .draft
            .as_ref()
            .and_then(|d| sendito_store::request_file::parse(d).ok());
        let req = match (&draft, &saved) {
            (Some(d), _) => d.clone(),
            (None, Some(s)) => s.clone(),
            (None, None) => return,
        };
        let name = t
            .path
            .as_deref()
            .map(|p| name_of(p).to_string())
            .unwrap_or_else(|| t.name.clone());
        let id = self.alloc_id();
        let mut tab = Tab::new(
            id,
            t.path.clone().filter(|_| saved.is_some()),
            name,
            &req,
            saved,
        );
        tab.ed.set_vim(self.vim);
        tab.refresh_model();
        self.tabs.push(tab);
    }

    pub fn alloc_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Drops a confirmation or note (not warnings or errors): a new action
    /// makes it stale.
    pub(crate) fn clear_transient_status(&mut self) {
        if matches!(self.status, Some((_, StatusKind::Ok | StatusKind::Info, _))) {
            self.status = None;
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>, kind: StatusKind) {
        let msg = msg.into();
        match kind {
            StatusKind::Warn => sendito_store::debug_log::log("WARN", &msg),
            StatusKind::Error => sendito_store::debug_log::log("ERROR", &msg),
            StatusKind::Info | StatusKind::Ok => {}
        }
        self.status = Some((msg, kind, Instant::now()));
    }

    pub fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    fn tab_by_id(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn session(&self) -> Session {
        // Run tabs are not kept: the active index counts the other tabs.
        let active_tab = (self.tabs.iter().take(self.active + 1))
            .filter(|t| t.run.is_none())
            .count()
            .saturating_sub(1);
        Session {
            active_env: self.active_env.clone(),
            active_tab,
            tabs: self
                .tabs
                .iter()
                .filter(|t| t.run.is_none())
                .map(|t| SessionTab {
                    path: t.path.clone(),
                    name: t.name.clone(),
                    // Tabs without a file always keep their request here.
                    draft: if t.folder.is_some() {
                        t.dirty()
                            .then(|| sendito_store::folder::to_toml(&t.folder_settings()))
                    } else if t.dirty() || t.path.is_none() {
                        Some(sendito_store::request_file::to_toml(&t.model))
                    } else {
                        None
                    },
                    folder: t.folder.clone(),
                    pinned: t.pinned,
                })
                .collect(),
            layout: self.layout.clone(),
            expanded: self.tree.expanded_list(),
            favorites: self.tree.favorites.clone(),
            runtime_vars: self
                .runtime
                .iter()
                .filter(|(_, v)| !v.secret)
                .map(|(k, v)| (k.clone(), v.value.clone()))
                .collect(),
            config_scope: self.config_scope,
            prompt_values: self.prompt_values.clone(),
        }
    }

    pub fn save_session(&mut self) {
        let path = sendito_store::session::session_path(&self.project.root);
        if let Err(e) = sendito_store::session::save(&path, &self.session()) {
            self.set_status(format!("could not save session: {e}"), StatusKind::Warn);
        }
        self.session_dirty = false;
        self.last_session_save = Instant::now();
    }

    /// Periodic work: save the session a moment after changes, expire status
    /// messages and repeat a watched request. Returns whether anything changed
    /// that needs a redraw.
    pub fn tick(&mut self) -> bool {
        if self.session_dirty && self.last_session_save.elapsed() > Duration::from_secs(2) {
            self.save_session();
        }
        // A note or a confirmation lasts `NOTE_TTL` (or until the next key);
        // a warning or an error stays until a new message replaces it.
        let expired = matches!(
            &self.status,
            Some((_, StatusKind::Info | StatusKind::Ok, at)) if at.elapsed() > NOTE_TTL
        );
        if expired {
            self.status = None;
        }
        let ran = self.run_due_queries() || expired;
        let diag = self.run_due_diagnostics(Instant::now());
        let searched = self.run_search_due(Instant::now());
        if self.reload_lua_catalog() || self.reload_external_changes() {
            return true;
        }
        self.mcp_pool
            .reap(Duration::from_secs(self.project.config.mcp.idle_timeout_s));
        // Skip missed intervals while a request is running. Each watched tab
        // can continue in the background; dialogs pause automatic sends.
        let now = Instant::now();
        let bell_after = self.project.config.ui.bell_after_s;
        for tab in &mut self.tabs {
            if let Some(r) = &mut tab.running {
                if !r.bell_rang
                    && bell_after > 0
                    && r.started.elapsed() >= Duration::from_secs(bell_after)
                {
                    r.bell_rang = true;
                    self.bell = true;
                }
                if let Some(w) = &mut tab.watch
                    && now >= w.next
                {
                    w.next = now + w.interval;
                }
            }
        }
        // The keymap editor ends a recording after a pause.
        if let Some(Overlay::Keymap(e)) = &mut self.overlay {
            return e.capture_due() || ran;
        }
        if self.overlay.is_some() {
            return ran;
        }
        let due: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(i, tab)| {
                (tab.ed.kind == Kind::Http
                    && tab.running.is_none()
                    && tab.watch.as_ref().is_some_and(|w| now >= w.next))
                .then_some(i)
            })
            .collect();
        let active = self.active;
        let mut changed = false;
        for i in due {
            self.tabs[i].refresh_model();
            let (request, names) = self.effective(&self.tabs[i]);
            let undefined = !runner::unresolved(&request, &names).is_empty()
                || !sendito_core::template::empty_placeholders(
                    &sendito_store::request_file::to_toml(&request),
                )
                .is_empty();
            if undefined {
                self.tabs[i].watch = None;
                self.set_status(
                    "watch stopped: request has unresolved variables",
                    StatusKind::Warn,
                );
            } else {
                // `send_opts` uses the active index for the duration of this
                // synchronous setup only; restore focus before processing events.
                self.active = i;
                self.send_opts(false, true);
                self.active = active;
            }
            changed = true;
        }
        changed || ran || diag || searched
    }

    /// Runs the jq bar text whose typing pause ended. Returns whether one ran.
    fn run_due_queries(&mut self) -> bool {
        let now = Instant::now();
        let mut ran = false;
        for tab in &mut self.tabs {
            if let Some(r) = tab.response.as_mut() {
                ran |= r.run_due_query(now);
            }
        }
        ran
    }

    /// Whether a jq bar text waits for its typing pause to end.
    pub fn query_due(&self) -> bool {
        self.tabs.iter().any(|t| {
            t.response
                .as_ref()
                .and_then(|r| r.query.as_ref())
                .is_some_and(|q| q.due.is_some())
        })
    }

    /// Reloads the Lua catalog of the names scope when a catalog file was
    /// added, removed or written. It looks at most every 2 seconds. Returns
    /// whether it reloaded.
    fn reload_lua_catalog(&mut self) -> bool {
        if self.lua_stamp.1.elapsed() < Duration::from_secs(2) {
            return false;
        }
        let stamp = sendito_store::lua_lib::stamp(&self.project.envs.lua_dirs);
        let old = std::mem::replace(&mut self.lua_stamp, (stamp, Instant::now())).0;
        if stamp == old {
            return false;
        }
        let (catalog, errors) = runner::catalog(&self.project.envs);
        self.names.set_catalog(catalog);
        match errors.first() {
            Some(e) => self.set_status(format!("Lua catalog: {e}"), StatusKind::Warn),
            None => self.set_status("Lua catalog reloaded", StatusKind::Info),
        }
        true
    }

    /// Starts or stops re-sending the active request every `secs` seconds
    /// (`:watch [s]`, the watch key).
    fn toggle_watch(&mut self, secs: Option<u64>) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        if tab.watch.take().is_some() {
            self.set_status("watch off", StatusKind::Info);
            return;
        }
        if tab.ed.kind != Kind::Http {
            self.set_status(
                "watch repeats HTTP requests; send gRPC and MCP calls yourself",
                StatusKind::Warn,
            );
            return;
        }
        let s = secs.unwrap_or_else(|| self.project.config.ui.watch_interval_s.max(1));
        if !(1..=86_400).contains(&s) {
            self.set_status(
                "watch interval must be between 1 and 86400 seconds",
                StatusKind::Error,
            );
            return;
        }
        let needs = self.active_env_production
            && sendito_core::fingerprint::needs_production_confirmation(&tab.model);
        if needs {
            let env = self.active_env.clone().unwrap_or_default();
            let message = format!(
                "Watch {} in environment \"{env}\" marked production? Each repeat will send it.",
                tab.badge()
            );
            self.overlay = Some(Overlay::Confirm(Confirm::new(
                "Production environment",
                message,
                vec!["Start watch".into(), "Cancel".into()],
                ConfirmAction::StartWatch {
                    seconds: s,
                    options: crate::tab::WatchOptions::default(),
                },
            )));
            return;
        }
        self.start_watch(s, crate::tab::WatchOptions::default(), false);
    }

    pub(super) fn start_watch(
        &mut self,
        seconds: u64,
        options: crate::tab::WatchOptions,
        production_confirmed: bool,
    ) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let mut watch = Watch::with_options(Duration::from_secs(seconds), options);
        watch.production_confirmed = production_confirmed;
        tab.watch = Some(watch);
        let key = self.keymap.hint(Action::WatchToggle, self.vim);
        self.set_status(
            format!(
                "watch on: sending every {seconds} s until {key}, cancel, close or change environment"
            ),
            StatusKind::Ok,
        );
    }

    /// The vim mode of the editor that has the keyboard, if one does.
    pub fn focused_vim_mode(&mut self) -> Option<VimMode> {
        let focus = self.focus;
        let tab = self.tabs.get_mut(self.active)?;
        match focus {
            Focus::Bar(p) => tab.ed.bar_text(p).map(|e| e.vim),
            Focus::ReqBody => match tab.current_field() {
                Some(f) if f.is_table() => tab
                    .ed
                    .table_mut(f)
                    .and_then(|t| t.editor_mut().map(|e| e.vim)),
                Some(f) => tab.ed.text_mut(f).map(|e| e.vim),
                None => None,
            },
            _ => None,
        }
    }

    /// The terminal window title: the open request and the collection.
    pub fn window_title(&self) -> String {
        match self.tab() {
            Some(t) => format!("sendito · {} · {}", t.title(), self.project.name),
            None => format!("sendito · {}", self.project.name),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.mcp_discovery.is_some()
            || self.schema_job.is_some()
            || self.oauth_login.is_some()
            || self.tabs.iter().any(|t| t.running.is_some())
    }
}
