//! The menu of the right button: the commands of the pane or of the dialog
//! under the pointer, listed at the pointer with their keys. The list of a
//! pane comes from the keymap, so user overrides show, and leaves out the
//! commands that do nothing in the current state. A dialog lists the commands
//! that its own keys run.

use super::*;
use crate::keymap::{MenuGroup, menu_entry};
use crate::overlay::env_editor::{FILE, holds_secret};
use crate::records::RecordKind;

/// The actions a pane menu leaves out: cursor and focus movement, the keys
/// that only a text widget or a dialog reads, and completion.
const MENU_EXCLUDED: &[Action] = &[
    Action::CursorUp,
    Action::CursorDown,
    Action::PageUp,
    Action::PageDown,
    Action::Top,
    Action::Bottom,
    Action::ScrollLeft,
    Action::ScrollRight,
    Action::FocusLeft,
    Action::FocusDown,
    Action::FocusUp,
    Action::FocusRight,
    Action::FocusNext,
    Action::FocusPrev,
    Action::NextTab,
    Action::PrevTab,
    Action::NextSubTab,
    Action::PrevSubTab,
    Action::SubTab1,
    Action::SubTab2,
    Action::SubTab3,
    Action::SubTab4,
    Action::SubTab5,
    Action::SubTab6,
    Action::ToggleSidebar,
    Action::Zoom,
    Action::GrowSidebar,
    Action::ShrinkSidebar,
    Action::GrowRequest,
    Action::ShrinkRequest,
    Action::Undo,
    Action::Redo,
    Action::SelectAll,
    Action::Copy,
    Action::Cut,
    Action::Paste,
    Action::NextCell,
    Action::Complete,
    Action::PaneMenu,
    Action::JqComplete,
    Action::JqHistoryPrev,
    Action::JqHistoryNext,
    Action::JqBypass,
];

/// The commands of the rows, without the group titles.
fn commands(rows: &[MenuRow]) -> impl Iterator<Item = Action> + '_ {
    rows.iter().filter_map(|r| match r {
        MenuRow::Command(a, _) => Some(*a),
        MenuRow::Group(_) => None,
    })
}

impl ContextMenu {
    /// The command of row `i`: `None` for a group title or outside the rows.
    pub fn command(&self, i: usize) -> Option<Action> {
        match self.rows.get(i)? {
            MenuRow::Command(a, _) => Some(*a),
            MenuRow::Group(_) => None,
        }
    }

    /// Moves the selection to the previous command (`step < 0`) or to the
    /// next one; the group titles are skipped.
    fn move_sel(&mut self, step: isize) {
        self.sel = if step < 0 {
            (0..self.sel)
                .rev()
                .find(|&i| self.command(i).is_some())
                .unwrap_or(self.sel)
        } else {
            (self.sel + 1..self.rows.len())
                .find(|&i| self.command(i).is_some())
                .unwrap_or(self.sel)
        };
    }
}

impl App {
    /// Whether a command does something in the state of the app now. A menu
    /// leaves out a command whose handler would only report that it does not
    /// apply; the rules follow the handlers of `dispatch`.
    /// The hints and the Ctrl+W box hide a command that does not apply, as
    /// the menu of the right button does.
    pub(crate) fn action_applies(&self, a: Action) -> bool {
        use Action::*;
        let tab = self.tab();
        let in_tree = self.focus == Focus::Sidebar && self.sidebar_mode == SidebarMode::Tree;
        match a {
            // The tree commands that need a selected row.
            TreeOpen | TreeExpand | TreeCollapse | TreeRename => self.tree.selected_row().is_some(),
            TreeDuplicate | TreeDelete | TreeMove | TreeToggleMark => {
                self.tree.selected_row().is_some() || !self.tree.marked.is_empty()
            }
            TreeClearMarks => !self.tree.marked.is_empty(),
            // A favorite is a request of the tree, or the request of the tab.
            ToggleFavorite => {
                if in_tree {
                    self.tree.selected_row().is_some_and(|r| !r.is_folder())
                        || !self.tree.marked.is_empty()
                } else {
                    tab.is_some_and(|t| t.folder.is_none() && t.path.is_some())
                }
            }
            CloseTab | TogglePin | RevealSecrets => tab.is_some(),
            // Save writes the changes of a tab; a new request asks for its name.
            Save => tab.is_some_and(|t| t.run.is_none() && t.dirty()),
            Send => match tab {
                // The history sends the selected entry again.
                None => self.focus == Focus::Sidebar && self.sidebar_mode == SidebarMode::History,
                // A folder is not sent. A running call refuses a second one,
                // unless it takes more input.
                Some(t) => {
                    t.folder.is_none() && t.running.as_ref().is_none_or(|r| r.streaming_input)
                }
            },
            // Cancel stops the request in view, its watch, or a background job.
            Cancel => {
                tab.is_some_and(|t| t.running.is_some() || t.watch.is_some())
                    || self.cookies_job.is_some()
                    || self.oauth_login.is_some()
                    || self.mcp_discovery.is_some()
                    || self.schema_job.is_some()
            }
            // End stream closes an open stream or session.
            EndStream => tab.is_some_and(|t| {
                t.run.is_none() && t.running.as_ref().is_some_and(|r| r.control.is_some())
            }),
            // The watch repeats HTTP requests; it is always turned off here.
            WatchToggle => tab
                .is_some_and(|t| t.run.is_none() && (t.watch.is_some() || t.ed.kind == Kind::Http)),
            ExportCurl => {
                (in_tree && !self.tree.marked.is_empty())
                    || tab.is_some_and(|t| t.run.is_none() && t.folder.is_none())
            }
            FormatBody | ExternalEdit | MoveToSecret => {
                tab.is_some_and(|t| t.run.is_none() && t.folder.is_none())
            }
            // "Pick value" picks an MCP server, an MCP tool or an OAuth identity.
            PickValue => tab.is_some_and(|t| {
                t.ed.kind == Kind::Mcp || t.current_field() == Some(Field::AuthOAuthName)
            }),
            InspectValue => tab.is_some_and(|t| t.response.is_some() && t.resp_tab < 2),
            // The response viewer needs a response.
            ViewPretty | ViewRaw | ViewHex | Search | Filter | FilterHere | CopyPath
            | PrevMessage | NextMessage | SearchNext | SearchPrev | FoldToggle | FoldAll
            | UnfoldAll | ToggleWrap | CopyBody | SaveBody | OpenPager => {
                tab.is_some_and(|t| t.response.is_some())
            }
            _ => true,
        }
    }

    /// The keymap contexts of the focus and the first that is not `Global`.
    pub(super) fn menu_contexts(&mut self) -> (Vec<Ctx>, Ctx) {
        let ctxs = self.contexts();
        let own = ctxs
            .iter()
            .copied()
            .find(|c| *c != Ctx::Global)
            .unwrap_or(Ctx::Global);
        (ctxs, own)
    }

    /// The rows of the menu of the focused pane: the commands of its own
    /// context in table order, then the global ones by group, each group
    /// under its title. A command appears once, and only where it applies.
    fn pane_menu_rows(&mut self) -> Vec<MenuRow> {
        let (ctxs, _) = self.menu_contexts();
        let own: Vec<Ctx> = ctxs.into_iter().filter(|c| *c != Ctx::Global).collect();
        let mut global = self.keymap.actions_in(&[Ctx::Global], self.vim);
        global.sort_by_key(|a| menu_entry(*a).0);
        let mut rows: Vec<MenuRow> = Vec::new();
        let mut group: Option<MenuGroup> = None;
        // The global commands go under the title of their group, unless the
        // title of the menu already says it.
        let title = self.menu_title();
        let mut add = |rows: &mut Vec<MenuRow>, a: Action, grouped: bool| {
            if MENU_EXCLUDED.contains(&a)
                || !self.action_applies(a)
                || commands(rows).any(|x| x == a)
            {
                return;
            }
            let (g, label) = menu_entry(a);
            if grouped && group != Some(g) {
                if g.title() != title {
                    rows.push(MenuRow::Group(g.title()));
                }
                group = Some(g);
            }
            rows.push(MenuRow::Command(a, label));
        };
        for a in self.keymap.actions_in(&own, self.vim) {
            add(&mut rows, a, false);
        }
        for a in global {
            add(&mut rows, a, true);
        }
        rows
    }

    /// The title of the menu of the focused pane.
    fn menu_title(&self) -> &'static str {
        match self.focus {
            Focus::Sidebar if self.sidebar_mode == SidebarMode::Tree => Ctx::Tree.name(),
            Focus::Sidebar => "History",
            Focus::Filter => "Filter",
            Focus::Bar(_) | Focus::ReqTabs | Focus::ReqBody => "Request",
            Focus::RespTabs | Focus::RespBody => Ctx::Response.name(),
            Focus::RespQuery => Ctx::Query.name(),
        }
    }

    /// Opens the menu of the focused pane at the pointer. Returns false when
    /// the pane has no command.
    pub(super) fn open_pane_menu(&mut self, at: (u16, u16)) -> bool {
        let (_, ctx) = self.menu_contexts();
        let rows = self.pane_menu_rows();
        if rows.is_empty() {
            return false;
        }
        let title = self.menu_title().to_owned();
        self.menu = Some(ContextMenu {
            at,
            ctx,
            title,
            rows,
            sel: 0,
        });
        true
    }

    /// The commands of the open dialog and the title of its menu, or `None`
    /// for an overlay whose keys are not dialog commands.
    fn dialog_commands(&self) -> Option<(String, Vec<(Action, &'static str)>)> {
        match self.overlay.as_ref()? {
            Overlay::Env(e) => {
                let mut rows = vec![
                    (Action::DialogConfirm, "save"),
                    (Action::DialogNew, "new"),
                    (Action::DialogPrevEnv, "previous environment"),
                    (Action::DialogNextEnv, "next environment"),
                ];
                let cell = e.selected_type().filter(|_| e.table.sel_col == 2);
                if matches!(cell, Some(t) if t == FILE || holds_secret(t)) {
                    rows.push((Action::DialogBrowse, "browse"));
                }
                rows.push((Action::DialogDelete, "delete row"));
                Some(("Environments".into(), rows))
            }
            Overlay::Records(e) => {
                let (title, extra) = match e.kind {
                    RecordKind::Mcp => ("MCP servers", (Action::DialogTest, "test")),
                    RecordKind::OAuth => ("OAuth identities", (Action::DialogSignIn, "sign in")),
                };
                Some((
                    title.into(),
                    vec![
                        (Action::DialogConfirm, "save"),
                        (Action::DialogNew, "new"),
                        extra,
                        (Action::DialogDelete, "delete entry"),
                    ],
                ))
            }
            Overlay::Keymap(_) => {
                Some(("Key bindings".into(), vec![(Action::DialogConfirm, "save")]))
            }
            Overlay::Prompt(p) => Some((p.title.clone(), vec![(Action::DialogConfirm, "confirm")])),
            Overlay::ThemeEditor(_) => {
                Some(("Theme editor".into(), vec![(Action::DialogConfirm, "save")]))
            }
            Overlay::DirtyTabs(_) => Some((
                "Close tabs?".into(),
                vec![(Action::DialogConfirm, "close tabs")],
            )),
            Overlay::Import(_) => Some(("Import".into(), vec![(Action::DialogConfirm, "import")])),
            Overlay::Palette(_)
            | Overlay::Help(_)
            | Overlay::Settings(_)
            | Overlay::Confirm(_)
            | Overlay::Picker(_)
            | Overlay::Report(_)
            | Overlay::Problems(_)
            | Overlay::WatchOptions(_) => None,
        }
    }

    /// Opens the menu of the focused pane at the top left of the pane
    /// (`Ctrl+W Space`), for the keyboard. Returns false when the pane has no
    /// command.
    pub(super) fn open_pane_menu_at_focus(&mut self) -> bool {
        if self.overlay.is_some() {
            return false;
        }
        let r = match self.focus {
            Focus::Sidebar | Focus::Filter => self.areas.tree,
            Focus::Bar(_) | Focus::ReqTabs | Focus::ReqBody => self.areas.request,
            Focus::RespTabs | Focus::RespBody | Focus::RespQuery => self.areas.response,
        };
        let opened = self.open_pane_menu((r.x, r.y));
        if !opened {
            self.set_status("This pane has no command now.", StatusKind::Info);
        }
        opened
    }

    /// Opens the menu of the open dialog at the pointer. Returns false when
    /// the dialog has no command.
    pub(super) fn open_dialog_menu(&mut self, at: (u16, u16)) -> bool {
        let Some((title, rows)) = self.dialog_commands() else {
            return false;
        };
        let rows = rows
            .into_iter()
            .map(|(a, label)| MenuRow::Command(a, label))
            .collect();
        self.menu = Some(ContextMenu {
            at,
            ctx: Ctx::Dialog,
            title,
            rows,
            sel: 0,
        });
        true
    }

    /// A key while the menu is open: ↑↓ move, Enter runs, Esc closes. Any
    /// other key closes the menu and goes on to the app. Returns false when
    /// the key goes on.
    pub(super) fn menu_key(&mut self, key: KeyEvent) -> bool {
        let Some(menu) = &mut self.menu else {
            return false;
        };
        match key.code {
            KeyCode::Up => menu.move_sel(-1),
            KeyCode::Down => menu.move_sel(1),
            KeyCode::Enter => {
                // `choose_menu` takes the menu.
                let chosen = self.menu.as_ref().and_then(|m| m.command(m.sel));
                if let Some(a) = chosen {
                    self.choose_menu(a);
                } else {
                    self.menu = None;
                }
            }
            KeyCode::Esc => self.menu = None,
            _ => {
                self.menu = None;
                return false;
            }
        }
        true
    }

    /// Runs a command of the menu, or says why it no longer applies: the
    /// context is read again, so a change of focus or of dialog refuses the
    /// command.
    pub(super) fn choose_menu(&mut self, a: Action) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        let (applies, label) = if menu.ctx == Ctx::Dialog {
            let rows = self.dialog_commands();
            let applies = rows
                .as_ref()
                .is_some_and(|(_, rows)| rows.iter().any(|(x, _)| *x == a));
            let label = rows
                .as_ref()
                .and_then(|(_, rows)| rows.iter().find(|(x, _)| *x == a))
                .map(|(_, l)| *l)
                .unwrap_or("")
                .to_owned();
            (applies, label)
        } else {
            // The commands of a pane follow from its context: the command
            // applies while the focus kept the context of the menu.
            let applies = self.menu_contexts().1 == menu.ctx && self.action_applies(a);
            (applies, a.description().to_owned())
        };
        if !applies {
            self.set_status(
                format!("{label} no longer applies here. Open the menu again."),
                StatusKind::Warn,
            );
        } else if menu.ctx == Ctx::Dialog {
            self.run_dialog_command(a);
        } else {
            self.dispatch(a);
        }
    }

    /// Runs a command of a dialog as its key: the dialog reads the key itself.
    fn run_dialog_command(&mut self, a: Action) {
        if matches!(self.overlay, Some(Overlay::Keymap(_))) {
            // The keymap editor reads Ctrl+S itself, not the keymap.
            self.overlay_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
        } else if let Some(c) = self.keymap.chord_in(Ctx::Dialog, a, self.vim) {
            self.overlay_key(KeyEvent::new(c.code, c.mods));
        }
    }
}
