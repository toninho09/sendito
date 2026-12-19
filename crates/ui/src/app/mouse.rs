//! Mouse: hit test, wheel, drag and clicks.

use super::*;

/// Columns that the horizontal wheel (or Shift and the wheel) moves.
const HSCROLL_STEP: isize = 6;

impl App {
    // ----- mouse --------------------------------------------------------

    pub(super) fn hit_at(&self, x: u16, y: u16) -> Option<(Rect, Hit)> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
            .cloned()
    }

    pub fn on_mouse(&mut self, m: MouseEvent) {
        let (x, y) = (m.column, m.row);
        self.hover = Some((x, y));
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                // A click starts a new action: an old message no longer applies.
                self.clear_transient_status();
                let double = self.last_click.is_some_and(|(t, lx, ly)| {
                    t.elapsed() < Duration::from_millis(400) && lx == x && ly == y
                });
                self.last_click = Some((Instant::now(), x, y));
                if let Some((rect, hit)) = self.hit_at(x, y) {
                    self.click(
                        hit,
                        rect,
                        x,
                        y,
                        double,
                        m.modifiers.contains(KeyModifiers::SHIFT),
                    );
                } else {
                    // A click on nothing still closes the Ctrl+W menu and the context menu.
                    self.pending.clear();
                    self.menu = None;
                }
            }
            MouseEventKind::Down(MouseButton::Right) => self.on_right_click(x, y),
            MouseEventKind::Down(MouseButton::Middle) => {
                if self.overlay.is_none()
                    && let Some((_, Hit::Tab(i))) = self.hit_at(x, y)
                {
                    self.active = i;
                    self.close_tab(false);
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => self.on_drag(x, y),
            MouseEventKind::Up(MouseButton::Left) => {
                if let Some(Drag::Tree {
                    rel, active: true, ..
                }) = self.drag.take()
                    && let Some(target) = self.drop_target.take()
                    && target != parent_rel(&rel)
                {
                    self.move_node(&rel, &target);
                }
                self.drag = None;
                self.drop_target = None;
            }
            MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight => {
                let d: isize = if m.kind == MouseEventKind::ScrollLeft {
                    -HSCROLL_STEP
                } else {
                    HSCROLL_STEP
                };
                self.hscroll_at(x, y, d);
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = m.kind == MouseEventKind::ScrollUp;
                if m.modifiers.contains(KeyModifiers::SHIFT) {
                    // Shift and the wheel scroll sideways.
                    self.hscroll_at(x, y, if up { -HSCROLL_STEP } else { HSCROLL_STEP });
                } else {
                    self.scroll_at(x, y, if up { -3 } else { 3 });
                }
            }
            _ => {}
        }
    }

    /// Scrolls sideways the viewer or the editor under the pointer. The
    /// response viewer does nothing while it wraps.
    pub(super) fn hscroll_at(&mut self, x: u16, y: u16, d: isize) {
        let inside = |r: Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
        if self.overlay.is_some() {
            let over_dialog = matches!(
                self.hit_at(x, y),
                Some((_, Hit::Overlay(h))) if h != OverlayHit::Outside
            );
            if over_dialog && let Some(ov) = &mut self.overlay {
                match ov {
                    Overlay::Report(r) => r.viewer.hscroll_by(d),
                    Overlay::Help(h) => h.viewer.hscroll_by(d),
                    _ => {}
                }
            }
            return;
        }
        if inside(self.areas.resp_body) {
            self.with_viewer(|v| v.hscroll_by(d));
        } else if inside(self.areas.req_body) {
            let rects = self.areas.field_rects.clone();
            if let Some(t) = self.tab_mut() {
                let fields = t.fields();
                for (i, r) in rects.iter().enumerate() {
                    if inside(*r)
                        && let Some(f) = fields.get(i)
                        && let Some(e) = t.ed.text_mut(*f)
                    {
                        e.scroll_col = (e.scroll_col as isize + d).max(0) as usize;
                    }
                }
            }
        }
    }

    pub(super) fn scroll_at(&mut self, x: u16, y: u16, d: isize) {
        let inside = |r: Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
        if self.overlay.is_some() {
            // Only the wheel over the dialog acts; the screen behind is modal.
            let over_dialog = matches!(
                self.hit_at(x, y),
                Some((_, Hit::Overlay(h))) if h != OverlayHit::Outside
            );
            if !over_dialog {
                return;
            }
            if let Some(ov) = &mut self.overlay {
                match ov {
                    Overlay::Report(r) => r.viewer.scroll_by(d),
                    Overlay::Help(h) => h.viewer.scroll_by(d),
                    Overlay::Picker(p) => {
                        let n = p.visible().len();
                        p.sel = crate::list::step(p.sel, d.signum(), n);
                    }
                    Overlay::Palette(p) => {
                        p.armed = true;
                        let n = p.visible().len();
                        p.sel = crate::list::step(p.sel, d.signum(), n);
                    }
                    Overlay::Settings(v) => v.step(d.signum()),
                    Overlay::Env(e) => e.table.move_selection(d.signum()),
                    Overlay::Records(e) => e.wheel(d.signum()),
                    Overlay::Keymap(e) => e.wheel(d.signum()),
                    Overlay::Prompt(p) => {
                        if let Some(hl) = p.open {
                            let n = p
                                .choices
                                .get(p.focus.wrapping_sub(1))
                                .map_or(0, |c| c.1.len());
                            if n > 0 {
                                p.open = Some(crate::list::cycle(hl, d.signum(), n));
                            }
                        }
                    }
                    _ => {}
                }
            }
            self.preview_picked_theme();
            return;
        }
        if inside(self.areas.sidebar) {
            if self.sidebar_mode == SidebarMode::Tree {
                let max = self.tree.max_scroll(
                    self.areas.tree.height as usize,
                    self.project.config.ui.sticky_folders,
                );
                self.tree.scroll =
                    ((self.tree.scroll as isize + d).clamp(0, max as isize)) as usize;
            } else {
                let last = self.history_max_scroll();
                self.history_scroll =
                    ((self.history_scroll as isize + d).clamp(0, last as isize)) as usize;
            }
        } else if inside(self.areas.resp_body) {
            self.with_viewer(|v| v.scroll_by(d));
        } else if inside(self.areas.req_body) {
            let rects = self.areas.field_rects.clone();
            if let Some(t) = self.tab_mut() {
                let fields = t.fields();
                for (i, r) in rects.iter().enumerate() {
                    if inside(*r)
                        && let Some(f) = fields.get(i)
                    {
                        if let Some(e) = t.ed.text_mut(*f) {
                            e.scroll_by(d);
                        } else if let Some(tb) = t.ed.table_mut(*f) {
                            let max = tb.rows.len() as isize;
                            tb.scroll = ((tb.scroll as isize + d).clamp(0, max)) as usize;
                        }
                    }
                }
            }
        }
    }

    /// Starts dragging the thumb of `id`; `grab` keeps the row of the thumb
    /// the pointer holds.
    fn grab_scrollbar(&mut self, id: ScrollId, y: u16) {
        let grab = self
            .scroll_bars
            .iter()
            .find(|s| s.id == id)
            .and_then(|sb| thumb(sb.outer, sb.pos, sb.len, sb.view).map(|(off, _)| (sb.outer, off)))
            .map_or(0, |(outer, off)| y.saturating_sub(outer.y + 1 + off as u16));
        self.drag = Some(Drag::Scroll { id, grab });
    }

    /// Whether the pointer is above the thumb of `id`: the page to go.
    fn on_thumb_top(&self, id: ScrollId, y: u16) -> bool {
        self.scroll_bars
            .iter()
            .find(|s| s.id == id)
            .and_then(|sb| thumb(sb.outer, sb.pos, sb.len, sb.view).map(|(off, _)| (sb.outer, off)))
            .is_none_or(|(outer, off)| y < outer.y + 1 + off as u16)
    }

    /// Moves the view of `id` one page up or down.
    fn page_scroll(&mut self, id: ScrollId, up: bool) {
        let Some(sb) = self.scroll_bars.iter().find(|s| s.id == id) else {
            return;
        };
        let pos = if up {
            sb.pos.saturating_sub(sb.view)
        } else {
            sb.pos + sb.view
        };
        self.set_scroll(id, pos);
    }

    /// Puts the view of `id` at `pos` in its content.
    fn set_scroll(&mut self, id: ScrollId, pos: usize) {
        match id {
            ScrollId::Tree => {
                let sticky = self.project.config.ui.sticky_folders;
                let max = self
                    .tree
                    .max_scroll(self.areas.tree.height as usize, sticky);
                self.tree.scroll = pos.min(max);
                self.tree.follow = false;
            }
            ScrollId::Response => self.with_viewer(|v| v.set_scroll(pos)),
        }
    }

    pub(super) fn on_drag(&mut self, x: u16, y: u16) {
        match self.drag.clone() {
            Some(Drag::Scroll { id, grab }) => {
                if let Some(sb) = self.scroll_bars.iter().find(|s| s.id == id) {
                    let off = y.saturating_sub(sb.outer.y + 1).saturating_sub(grab) as usize;
                    let pos = scroll_pos(sb.outer, off, sb.len, sb.view);
                    self.set_scroll(id, pos);
                }
            }
            Some(Drag::Sidebar) => {
                let w = if self.project.config.ui.sidebar == "right" {
                    self.size.0.saturating_sub(x)
                } else {
                    x.saturating_sub(self.areas.sidebar.x) + 1
                };
                self.layout.sidebar_width = w.clamp(16, self.size.0.saturating_sub(30).max(16));
                self.session_dirty = true;
            }
            Some(Drag::Split) => {
                let main = self.areas.main;
                if main.height > 4 {
                    let rel = y.saturating_sub(main.y) as u32 * 100 / main.height as u32;
                    self.layout.request_pct = (rel as u16).clamp(20, 80);
                    self.session_dirty = true;
                }
            }
            Some(Drag::Tree { rel, start, active }) => {
                let moved = start.0.abs_diff(x) > 1 || start.1 != y;
                let active = active || moved;
                self.drag = Some(Drag::Tree {
                    rel: rel.clone(),
                    start,
                    active,
                });
                if active {
                    self.drop_target = match self.hit_at(x, y) {
                        Some((_, Hit::TreeRow(i))) => self.tree.rows.get(i).map(|r| {
                            if r.is_folder() {
                                r.rel.clone()
                            } else {
                                parent_rel(&r.rel).to_string()
                            }
                        }),
                        Some((_, Hit::SidebarArea)) => Some(String::new()),
                        _ => None,
                    }
                    .filter(|t| *t != rel && !t.starts_with(&format!("{rel}/")));
                }
            }
            Some(Drag::Text { field, bar }) => {
                let rect = if bar {
                    self.areas.bar_url
                } else {
                    field
                        .and_then(|f| self.areas.field_rects.get(f).copied())
                        .unwrap_or_default()
                };
                let rx = x.saturating_sub(rect.x);
                let ry = y.saturating_sub(rect.y).min(rect.height.saturating_sub(1));
                if let Some(e) = self.focused_text() {
                    e.click(rx, ry, true);
                }
            }
            Some(Drag::Viewer { report, rect }) => {
                // The caret follows the pointer; past the edge the view
                // scrolls one line per event, like a drag on a list.
                let extend = |v: &mut Viewer| {
                    if y < rect.y {
                        v.scroll_by(-1);
                    } else if y >= rect.y + rect.height {
                        v.scroll_by(1);
                    }
                    let cx = x.max(rect.x).min(rect.x + rect.width.saturating_sub(1));
                    let cy = y.max(rect.y).min(rect.y + rect.height.saturating_sub(1));
                    if let Some(p) = v.pos_at(rect, cx, cy) {
                        v.select_extend(p);
                        v.follow_caret();
                    }
                };
                if report {
                    if let Some(Overlay::Report(r)) = &mut self.overlay {
                        extend(&mut r.viewer);
                    }
                } else {
                    self.with_viewer(extend);
                }
            }
            None => {}
        }
    }

    pub(super) fn click(
        &mut self,
        hit: Hit,
        rect: Rect,
        x: u16,
        y: u16,
        double: bool,
        shift: bool,
    ) {
        // A click on a menu runs that row: the Ctrl+W menu closes with its
        // pending keys, the menu of the right button with its checks. A click
        // elsewhere closes both and acts as usual.
        if let Hit::Menu(a) = hit {
            if let Some(a) = a {
                if self.menu.is_some() {
                    self.choose_menu(a);
                } else {
                    self.pending.clear();
                    self.dispatch(a);
                }
            }
            return;
        }
        self.pending.clear();
        self.menu = None;
        if self.overlay.is_some() {
            if let Hit::Overlay(oh) = hit {
                self.overlay_click(oh, rect, x, y, double);
            }
            return;
        }
        if let Hit::CompleteItem(i) = hit {
            if let Some(c) = &mut self.complete {
                // The list may have re-filtered since the frame was drawn.
                c.sel = i.min(c.items.len().saturating_sub(1));
            }
            self.complete_accept();
            return;
        }
        self.complete = None;
        let (rx, ry) = (x.saturating_sub(rect.x), y.saturating_sub(rect.y));
        // The stop button and the buttons of the response are reached only by
        // the mouse and keep the focus. Every other hit is pointed at first,
        // as the right button does, then acts on it.
        if !matches!(hit, Hit::Bar(3) | Hit::RespAction(_)) {
            self.point_at(&hit, ry);
        }
        match hit {
            Hit::Tab(i) => {
                self.set_active(i);
            }
            Hit::TabClose(i) => {
                self.active = i;
                self.close_tab(false);
            }
            Hit::NewTab => self.new_tab(Request::new_http()),
            Hit::EnvSelector => self.open_env_picker(),
            Hit::HelpButton => self.open_help(),
            Hit::MenuButton => self.open_palette(""),
            Hit::QuitButton => self.request_quit(),
            Hit::ScrollThumb(id) => self.grab_scrollbar(id, y),
            Hit::ScrollTrack(id) => {
                // A click on the track pages towards the pointer and takes
                // the thumb.
                let up = self.on_thumb_top(id, y);
                self.page_scroll(id, up);
                if let Some(sb) = self.scroll_bars.iter().find(|s| s.id == id)
                    && let Some((_, size)) = thumb(sb.outer, sb.pos, sb.len, sb.view)
                {
                    self.drag = Some(Drag::Scroll {
                        id,
                        grab: (size / 2) as u16,
                    });
                }
            }
            Hit::SidebarMode(m) => {
                self.sidebar_mode = m;
                if m == SidebarMode::History {
                    self.load_history();
                }
            }
            Hit::TreeRow(i) => {
                // A click on the arrow of a folder folds it, a double click
                // opens a request.
                if let Some(row) = self.tree.rows.get(i).cloned() {
                    let arrow_x = rect.x + (row.depth as u16) * 2;
                    if row.is_folder() && (double || x <= arrow_x + 1) {
                        self.tree.toggle(&row.rel);
                    } else if !row.is_folder() && double {
                        self.open_request(&row.rel);
                    }
                    self.drag = Some(Drag::Tree {
                        rel: row.rel,
                        start: (x, y),
                        active: false,
                    });
                }
            }
            Hit::HistoryRow(i) => {
                if double {
                    self.open_history(i, false);
                }
            }
            Hit::RecentRow(i) => self.open_history(i, false),
            Hit::FavoriteRow(rel) => self.open_request(&rel),
            Hit::Bar(p) => {
                let kind = self.tab().map(|t| t.ed.kind);
                match (kind, p) {
                    (Some(_), 2) => self.press_send_button(),
                    (Some(_), 3) => {
                        // Disabled does nothing: cancel() would also stop
                        // background jobs that do not belong to this tab.
                        if self.tab().is_some_and(|t| t.running.is_some()) {
                            self.dispatch(Action::Cancel);
                        }
                    }
                    (Some(Kind::Http), 0) => self.open_method_picker(None),
                    (Some(Kind::Grpc), 0) => self.open_grpc_method_picker(),
                    // The tool chip: a click places the caret (part 1 does the
                    // same for the server input); the ▾ area opens the list.
                    (Some(Kind::Mcp), 0) => {
                        if rx + 3 >= rect.width {
                            self.load_mcp_tools(true);
                        } else {
                            self.click_text(rx, ry, shift);
                            self.drag = Some(Drag::Text {
                                field: None,
                                bar: true,
                            });
                        }
                    }
                    // The endpoint input of every kind: place the caret.
                    (Some(_), 1) => {
                        self.click_text(rx, ry, shift);
                        self.drag = Some(Drag::Text {
                            field: None,
                            bar: true,
                        });
                    }
                    _ => {}
                }
            }
            Hit::ReqField(_) => {
                if let Some(t) = self.tab_mut()
                    && let Some(f) = t.current_field()
                {
                    if f.is_toggle() {
                        t.ed.cycle(f, 1);
                    } else if f.is_choice() {
                        self.open_choice_picker(f);
                        return;
                    }
                }
                self.changed();
            }
            Hit::ChoiceOption { index, .. } => {
                if let Some(t) = self.tab_mut()
                    && let Some(f) = t.current_field()
                {
                    t.ed.set_choice(f, index);
                }
                self.changed();
            }
            Hit::TextArea { field } => {
                self.click_text(rx, ry, shift);
                self.drag = Some(Drag::Text {
                    field: Some(field),
                    bar: false,
                });
            }
            Hit::TableCell { .. } => {
                let mut changed = false;
                if let Some(t) = self.tab_mut()
                    && let Some(f) = t.current_field()
                    && let Some(tb) = t.ed.table_mut(f)
                {
                    if tb.editing_text() {
                        // Clicking the trailing "add" row creates it.
                        tb.ensure_row();
                        if let Some(e) = tb.editor_mut() {
                            e.click(rx, ry, false);
                        }
                    } else {
                        changed = tb.activate(1);
                    }
                }
                if changed {
                    self.changed();
                }
            }
            Hit::TableToggle { .. } => {
                if let Some(t) = self.tab_mut()
                    && let Some(f) = t.current_field()
                    && let Some(tb) = t.ed.table_mut(f)
                {
                    tb.toggle_row();
                }
                self.changed();
            }
            Hit::TableDelete { .. } => {
                if let Some(t) = self.tab_mut()
                    && let Some(f) = t.current_field()
                    && let Some(tb) = t.ed.table_mut(f)
                {
                    tb.delete_row();
                }
                self.changed();
            }
            Hit::RespView => {
                // A click on the gutter, or a double click, folds. Any other
                // press starts a selection at the cell (Shift extends one).
                let fold = !shift && (x < rect.x + 2 || double);
                if fold {
                    self.with_viewer(|v| {
                        v.toggle_fold();
                    });
                } else {
                    let mut pressed = false;
                    self.with_viewer(|v| {
                        if let Some(p) = v.pos_at(rect, x, y) {
                            if shift {
                                v.select_extend(p);
                            } else {
                                v.select_at(p);
                            }
                            v.follow_caret();
                            pressed = true;
                        }
                    });
                    if pressed {
                        self.drag = Some(Drag::Viewer {
                            report: false,
                            rect,
                        });
                    }
                }
            }
            Hit::ViewMode(m) => self.set_view(m),
            Hit::RespAction(a) => match a {
                RespAction::Copy => self.copy_body(),
                RespAction::Save => self.prompt_save_body(),
                RespAction::Wrap => self.with_viewer(Viewer::toggle_wrap),
                RespAction::Cancel => self.cancel(),
                RespAction::SendMessage => self.send(false),
                RespAction::EndStream => self.end_stream(),
                RespAction::Template => self.load_schema(false, true, false),
                RespAction::Format => self.format_body(),
            },
            Hit::SidebarBorder => self.drag = Some(Drag::Sidebar),
            Hit::SplitBorder => self.drag = Some(Drag::Split),
            // Pointed at above, handled before the panes, or nothing to act on.
            Hit::SidebarArea
            | Hit::TreeFilter
            | Hit::ReqTab(_)
            | Hit::JsonError { .. }
            | Hit::ScriptError { .. }
            | Hit::Problems
            | Hit::RespTab(_)
            | Hit::RespQuery
            | Hit::StreamMsg(_)
            | Hit::Overlay(_)
            | Hit::CompleteItem(_)
            | Hit::Menu(_) => {}
        }
    }

    /// The right button: it focuses the pane or the row under the pointer as a
    /// click does, without acting, then opens the commands of that pane in a
    /// menu at the pointer. Over a dialog, the menu lists the commands of the
    /// dialog. Outside a pane, or on a dialog without commands, it opens the
    /// palette or does nothing.
    pub(super) fn on_right_click(&mut self, x: u16, y: u16) {
        self.clear_transient_status();
        self.pending.clear();
        self.complete = None;
        if self.menu.is_some() {
            match self.hit_at(x, y).map(|(_, h)| h) {
                Some(Hit::Menu(Some(a))) => return self.choose_menu(a),
                Some(Hit::Menu(None)) => return,
                _ => self.menu = None,
            }
        }
        if self.overlay.is_some() {
            self.open_dialog_menu((x, y));
            return;
        }
        let Some((rect, hit)) = self.hit_at(x, y) else {
            self.open_palette("");
            return;
        };
        let (rx, ry) = (x.saturating_sub(rect.x), y.saturating_sub(rect.y));
        // The caret goes to the pointer in the texts of the request, in the
        // endpoint input and in the tool chip of the strip.
        let mcp_chip =
            matches!(hit, Hit::Bar(0)) && self.tab().is_some_and(|t| t.ed.kind == Kind::Mcp);
        let text =
            matches!(hit, Hit::TextArea { .. } | Hit::Bar(1)) || (mcp_chip && rx + 3 < rect.width);
        if !self.point_at(&hit, ry) {
            self.open_palette("");
            return;
        }
        if text {
            self.place_caret(rx, ry);
        }
        if !self.open_pane_menu((x, y)) {
            self.open_palette("");
        }
    }

    /// Points at what a click points at, without acting: it focuses the pane,
    /// selects the row, the tab or the cell, and moves the cursor of the
    /// response viewer. The caret of a text does not move. Returns false for
    /// a hit that is not a pane with commands.
    fn point_at(&mut self, hit: &Hit, ry: u16) -> bool {
        match hit {
            Hit::SidebarArea | Hit::SidebarMode(_) => self.focus = Focus::Sidebar,
            Hit::TreeRow(i) => {
                self.focus = Focus::Sidebar;
                self.tree.selected = *i;
                // A click on a pinned folder scrolls the tree to it.
                self.tree.follow = true;
            }
            Hit::TreeFilter => {
                self.focus = Focus::Filter;
                self.sidebar_mode = SidebarMode::Tree;
            }
            Hit::HistoryRow(i) => {
                self.focus = Focus::Sidebar;
                self.history_sel = *i;
            }
            Hit::Bar(p) => {
                // The stop button (3) is mouse-only: it stays out of the
                // keyboard focus cycle (ctrl+w x cancels), and its menu is that
                // of the strip.
                self.focus = Focus::Bar((*p).min(2));
            }
            Hit::ReqTab(i) => {
                self.focus = Focus::ReqTabs;
                if let Some(t) = self.tab_mut() {
                    t.req_tab = *i;
                    t.field = 0;
                }
            }
            Hit::ReqField(i) | Hit::ChoiceOption { field: i, .. } => {
                self.focus = Focus::ReqBody;
                if let Some(t) = self.tab_mut() {
                    t.field = *i;
                }
            }
            Hit::Problems => self.open_problems(),
            Hit::JsonError { line, col } => {
                if let Some(t) = self.tab_mut()
                    && let Some(i) = t.fields().iter().position(|f| f.is_multiline())
                {
                    t.field = i;
                    if let Some(f) = t.current_field()
                        && let Some(e) = t.ed.text_mut(f)
                    {
                        e.move_to(Pos {
                            row: *line,
                            col: *col,
                        });
                    }
                    self.focus = Focus::ReqBody;
                }
            }
            Hit::ScriptError {
                origin,
                section,
                line,
            } => {
                // A folder script has no editor of its own: the status says
                // where it comes from.
                if origin != "request" {
                    self.set_status(
                        format!("the script comes from folder \"{origin}\""),
                        StatusKind::Warn,
                    );
                    return true;
                }
                if let Some(t) = self.tab_mut() {
                    t.ed.script_section = *section;
                    for i in 0..t.ed.tab_names().len() {
                        if let Some(pos) =
                            t.ed.fields(i).iter().position(|f| *f == Field::ScriptCode)
                        {
                            t.req_tab = i;
                            t.field = pos;
                            break;
                        }
                    }
                    if let Some(e) = t.ed.text_mut(Field::ScriptCode) {
                        e.move_to(Pos {
                            row: line.saturating_sub(1),
                            col: 0,
                        });
                    }
                    self.focus = Focus::ReqBody;
                }
            }
            Hit::TextArea { field } => {
                self.focus = Focus::ReqBody;
                if let Some(t) = self.tab_mut() {
                    t.field = *field;
                }
            }
            Hit::TableCell { field, row, col } => self.select_cell(*field, *row, *col),
            Hit::TableToggle { field, row } | Hit::TableDelete { field, row } => {
                self.select_cell(*field, *row, 0);
            }
            Hit::RespTab(i) => {
                self.focus = Focus::RespTabs;
                if let Some(t) = self.tab_mut() {
                    t.resp_tab = *i;
                }
            }
            Hit::RespView => {
                self.focus = Focus::RespBody;
                self.with_viewer(|v| v.click(ry));
            }
            Hit::RespQuery => self.focus = Focus::RespQuery,
            Hit::StreamMsg(i) => {
                self.focus = Focus::RespBody;
                if let Some(r) = self.tab_mut().and_then(|t| t.response.as_mut()) {
                    r.set_message(*i);
                }
            }
            Hit::ViewMode(_) | Hit::RespAction(_) => self.focus = Focus::RespBody,
            _ => return false,
        }
        true
    }

    /// Puts the caret of the focused text at a left click.
    fn click_text(&mut self, rx: u16, ry: u16, shift: bool) {
        if let Some(e) = self.focused_text() {
            e.click(rx, ry, shift);
        }
    }

    /// Puts the caret of the focused text at the click, unless the text has a
    /// selection: the right button keeps it.
    fn place_caret(&mut self, rx: u16, ry: u16) {
        if let Some(e) = self.focused_text()
            && e.selection().is_none()
        {
            e.click(rx, ry, false);
        }
    }

    /// Focuses a table field and selects a cell, without activating it.
    fn select_cell(&mut self, field: usize, row: usize, col: usize) {
        self.focus = Focus::ReqBody;
        if let Some(t) = self.tab_mut() {
            t.field = field;
            if let Some(f) = t.current_field()
                && let Some(tb) = t.ed.table_mut(f)
            {
                tb.select(row, col);
            }
        }
    }

    pub(super) fn overlay_click(
        &mut self,
        oh: OverlayHit,
        rect: Rect,
        x: u16,
        y: u16,
        double: bool,
    ) {
        let Some(mut ov) = self.overlay.take() else {
            return;
        };
        let mut keep = true;
        match (&mut ov, oh) {
            // The env and MCP editors route outside clicks through Esc so a
            // dirty editor still asks to save instead of dropping changes.
            (Overlay::Env(_), OverlayHit::Outside) => {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                return;
            }
            (Overlay::Picker(p), OverlayHit::Outside)
                if matches!(
                    p.action,
                    PickAction::EnvFile { .. }
                        | PickAction::SettingFile { .. }
                        | PickAction::ThemeSave
                ) || p.action.is_theme() =>
            {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                return;
            }
            (
                Overlay::Records(_) | Overlay::Keymap(_) | Overlay::ThemeEditor(_),
                OverlayHit::Outside,
            ) => {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                return;
            }
            // A "new environment" prompt returns to the env editor parked
            // behind it, as Esc does, so the editor's changes are kept.
            (Overlay::Prompt(p), OverlayHit::Outside)
                if !p.pending() && matches!(p.action, PromptAction::NewEnv) =>
            {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                return;
            }
            // A prompt or import dialog drops what was typed in it: ask first.
            (Overlay::Prompt(p), OverlayHit::Outside) if p.pending() => {
                let title = p.title.clone();
                self.parked_dialog = Some(ov);
                self.overlay = Some(Overlay::Confirm(Confirm::new(
                    "Unsaved text",
                    format!("Discard the text typed into \"{title}\"?"),
                    vec!["Discard".into(), "Keep editing".into()],
                    ConfirmAction::DialogClose,
                )));
                return;
            }
            (Overlay::Import(i), OverlayHit::Outside) if i.pending() => {
                self.parked_dialog = Some(ov);
                self.overlay = Some(Overlay::Confirm(Confirm::new(
                    "Unsaved text",
                    "Discard the text typed into \"Import\"?",
                    vec!["Discard".into(), "Keep editing".into()],
                    ConfirmAction::DialogClose,
                )));
                return;
            }
            (Overlay::Import(_), OverlayHit::Outside) => keep = false,
            // A quit question stays: a click on its backdrop answers nothing.
            (_, OverlayHit::Outside) => {
                keep = matches!(ov, Overlay::Confirm(_) | Overlay::DirtyTabs(_))
            }
            (Overlay::Picker(p), OverlayHit::Input) => {
                p.filter.click(x.saturating_sub(rect.x), 0, false);
            }
            (Overlay::Picker(p), OverlayHit::Item(i)) => {
                p.sel = i;
                if let Some(idx) = p.selected() {
                    let (action, item, detail) = (
                        p.action.clone(),
                        p.items[idx].clone(),
                        p.details.get(idx).cloned(),
                    );
                    self.pick(action, idx, &item, detail);
                }
                keep = false;
            }
            (Overlay::Palette(p), OverlayHit::Input) => {
                p.input.click(x.saturating_sub(rect.x), 0, false);
            }
            (Overlay::Palette(p), OverlayHit::Item(i)) => {
                p.sel = i;
                // Running the row is what Enter would do: it needs `armed`.
                p.armed = true;
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                return;
            }
            (Overlay::Confirm(c), OverlayHit::Button(i)) => {
                let action = c.action.clone();
                self.confirm(action, i);
                keep = false;
            }
            (Overlay::ThemeEditor(e), OverlayHit::ThemeName) => {
                e.editing_name = true;
                e.name.click(x.saturating_sub(rect.x), 0, false);
            }
            (Overlay::ThemeEditor(e), OverlayHit::ThemeColor(i)) => {
                if e.sel != i {
                    e.select(i);
                }
                e.editing_name = false;
            }
            (Overlay::ThemeEditor(_), OverlayHit::Button(i)) => {
                self.overlay = Some(ov);
                if i == 0 {
                    self.overlay_theme_save();
                } else {
                    self.overlay_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                }
                return;
            }
            (Overlay::DirtyTabs(d), OverlayHit::DirtyRow(i)) => d.sel = i,
            (Overlay::DirtyTabs(d), OverlayHit::DirtyChoice { row, choice }) => {
                if let Some(r) = d.rows.get_mut(row) {
                    r.1 = choice;
                }
                d.sel = row;
            }
            (Overlay::DirtyTabs(_), OverlayHit::Button(0)) => {
                if let Overlay::DirtyTabs(d) = &mut ov {
                    let rows = std::mem::take(&mut d.rows);
                    self.close_dirty_tabs(rows);
                }
                keep = false;
            }
            (Overlay::DirtyTabs(_), OverlayHit::Button(_)) => {
                self.set_status("staying: nothing was saved or discarded", StatusKind::Info);
                keep = false;
            }
            // A click selects a setting; the value chip (or a double click)
            // changes it, matching the keyboard's ←/→.
            (Overlay::Settings(v), OverlayHit::Item(i)) => {
                v.sel = i;
                v.edit = None;
                if double {
                    self.click_setting(v, i);
                }
            }
            (Overlay::Settings(v), OverlayHit::Value(i)) => {
                v.sel = i;
                self.click_setting(v, i);
            }
            // The Global / Project tabs choose the file.
            (Overlay::Settings(_), OverlayHit::Choice(i)) => {
                let want = if i == 0 {
                    ConfigScope::Global
                } else {
                    ConfigScope::Project
                };
                if self.config_scope != want {
                    self.change_setting(SettingId::Scope, 1);
                }
            }
            (Overlay::Prompt(p), OverlayHit::Choice(k)) => {
                p.focus = k + 1;
                p.open = p.choices.get(k).map(|c| c.2);
            }
            (Overlay::Prompt(p), OverlayHit::PromptOption(j)) => {
                if let Some(c) = p.choices.get_mut(p.focus.wrapping_sub(1)) {
                    c.2 = j.min(c.1.len().saturating_sub(1));
                }
                p.open = None;
                p.focus = 0;
            }
            (Overlay::Prompt(p), OverlayHit::Input) => {
                p.focus = 0;
                p.input.click(x.saturating_sub(rect.x), 0, false);
            }
            (Overlay::Prompt(_), OverlayHit::Button(0)) => {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                return;
            }
            (Overlay::Prompt(_), OverlayHit::Button(_)) => {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                return;
            }
            (Overlay::Import(i), OverlayHit::Input) => {
                i.input
                    .click(x.saturating_sub(rect.x), y.saturating_sub(rect.y), false)
            }
            (Overlay::Import(_), OverlayHit::Button(0)) => {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE));
                return;
            }
            (Overlay::Import(_), OverlayHit::Button(_)) => keep = false,
            (Overlay::Env(e), OverlayHit::EnvDelete(row)) => {
                // The row's ✕, same as Ctrl+D.
                e.table.sel_row = row.min(e.table.rows.len());
                if e.table.delete_row() {
                    e.dirty = true;
                }
            }
            (Overlay::Env(e), OverlayHit::EnvTab(i)) => {
                if e.dirty {
                    e.error = Some("save (Ctrl+S) or discard changes before switching".into());
                } else {
                    e.current = i;
                    let mut ed = std::mem::take(e);
                    self.load_env_into(&mut ed);
                    *e = ed;
                }
            }
            (Overlay::Env(e), OverlayHit::EnvDotenv) => {
                e.focus = EnvFocus::Dotenv;
                e.dotenv.click(x.saturating_sub(rect.x), 0, false);
            }
            (Overlay::Env(e), OverlayHit::EnvProduction) => {
                e.focus = EnvFocus::Production;
                e.production = !e.production;
                e.dirty = true;
            }
            // A click on the value lists the themes, as in Settings.
            (Overlay::Env(e), OverlayHit::EnvTheme) => {
                e.focus = EnvFocus::Theme;
                let ed = std::mem::take(e);
                self.open_env_theme_picker(ed);
                return;
            }
            (Overlay::Env(e), OverlayHit::EnvCell { row, col }) => {
                e.focus = EnvFocus::Table;
                e.table.select(row, col);
                if e.table.editing_text() {
                    e.table.ensure_row();
                    if let Some(ed) = e.table.editor_mut() {
                        ed.click(x.saturating_sub(rect.x), 0, false);
                    }
                } else if e.table.activate(1) {
                    e.dirty = true;
                    self.refresh_env_rows(e);
                }
            }
            (Overlay::Env(_), OverlayHit::Button(0)) => {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
                return;
            }
            (Overlay::Env(_), OverlayHit::Button(1)) => {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL));
                return;
            }
            (Overlay::Env(_), OverlayHit::Button(_)) => {
                self.overlay = Some(ov);
                self.overlay_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                return;
            }
            (Overlay::Records(e), OverlayHit::RecButton(i)) => {
                let key = match (i, e.kind) {
                    (0, _) => KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
                    (1, _) => KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL),
                    (2, crate::records::RecordKind::Mcp) => {
                        KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL)
                    }
                    (2, _) => KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL),
                    _ => {
                        // Close: Esc from the list closes (it asks first
                        // when there are changes).
                        e.pane = crate::records::Pane::List;
                        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)
                    }
                };
                self.overlay = Some(ov);
                self.overlay_key(key);
                return;
            }
            (
                Overlay::Records(e),
                hit @ (OverlayHit::RecList(_)
                | OverlayHit::RecField(_)
                | OverlayHit::RecCell { .. }
                | OverlayHit::RecDelete { .. }),
            ) => e.click(hit, x.saturating_sub(rect.x)),
            (Overlay::Keymap(e), OverlayHit::KeyTab(i)) => {
                e.mode = i.min(crate::keymap_editor::KEYMAP_MODES.len() - 1);
            }
            (Overlay::Keymap(e), OverlayHit::KeyRow(i)) => e.sel = i,
            (Overlay::Keymap(_), OverlayHit::KeyButton(i)) => {
                let key = match i {
                    0 => KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
                    1 => KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
                    2 => KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE),
                    _ => KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
                };
                self.overlay = Some(ov);
                self.overlay_key(key);
                return;
            }
            (Overlay::Report(r), OverlayHit::ReportView) => {
                // A press starts (or extends) a text selection in the value
                // window, like in the response pane.
                if let Some(p) = r.viewer.pos_at(rect, x, y) {
                    r.viewer.select_extend(p);
                    r.viewer.follow_caret();
                    self.drag = Some(Drag::Viewer { report: true, rect });
                }
            }
            (Overlay::Report(r), OverlayHit::Button(0)) => {
                let text = r
                    .viewer
                    .selection_text()
                    .unwrap_or_else(|| r.copy_text.clone());
                self.clipboard.set(text, false);
                r.copied = true;
                self.set_status("copied (sent to the terminal clipboard)", StatusKind::Ok);
            }
            (Overlay::Report(r), OverlayHit::Button(_)) => {
                if let Some(m) = r.close_status.clone() {
                    self.set_status(m, StatusKind::Ok);
                }
                keep = false;
            }
            (Overlay::Help(h), OverlayHit::Input) => {
                h.filter.click(x.saturating_sub(rect.x), 0, false);
            }
            (Overlay::Help(h), OverlayHit::Choice(i)) => h.select(i),
            (Overlay::Help(h), OverlayHit::Item(off)) => h
                .viewer
                .click((y.saturating_sub(rect.y) as usize + off).min(u16::MAX as usize) as u16),
            _ => {
                let _ = double;
            }
        }
        if keep && self.overlay.is_none() {
            self.overlay = Some(ov);
        }
    }
}
