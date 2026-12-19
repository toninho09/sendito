//! Keys for each overlay dialog.

use super::*;

impl App {
    // ----- overlay input ------------------------------------------------

    pub(super) fn overlay_key(&mut self, key: KeyEvent) {
        let Some(mut ov) = self.overlay.take() else {
            return;
        };
        // `C` swaps the value window for its "Copy as" picker. The window
        // parks behind the picker, so the swap needs ownership.
        let copy_as = key.code == KeyCode::Char('C')
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && matches!(&ov, Overlay::Report(r) if r.value_preview);
        if copy_as {
            if let Overlay::Report(r) = ov {
                self.open_copy_as(r);
            }
            return;
        }
        let keep = self.overlay_key_inner(&mut ov, key);
        if keep && self.overlay.is_none() {
            self.overlay = Some(ov);
        }
    }

    /// The dialog action of a key press (the `Dialogs` keymap context).
    pub(crate) fn dialog_action(&self, key: &KeyEvent) -> Option<Action> {
        match self
            .keymap
            .lookup(&[Ctx::Dialog], self.vim, &[Chord::from_event(key)])
        {
            Lookup::Action(a) => Some(a),
            _ => None,
        }
    }

    /// The first key of a dialog action, for buttons and messages.
    pub(crate) fn dialog_key(&self, a: Action) -> String {
        self.keymap.hint_in(Ctx::Dialog, a, self.vim)
    }

    /// Returns whether the overlay stays open.
    pub(super) fn overlay_key_inner(&mut self, ov: &mut Overlay, key: KeyEvent) -> bool {
        match ov {
            Overlay::Report(r) => self.report_key(r, key),
            Overlay::Problems(p) => self.problems_key(p, key),
            Overlay::WatchOptions(v) => self.watch_options_key(v, key),
            Overlay::Help(h) => self.help_key(h, key),
            Overlay::Settings(v) => self.settings_key(v, key),
            Overlay::Confirm(c) => self.confirm_key(c, key),
            Overlay::DirtyTabs(d) => self.dirty_tabs_key(d, key),
            Overlay::ThemeEditor(e) => self.theme_editor_key(e, key),
            Overlay::Picker(p) => self.picker_key(p, key),
            Overlay::Palette(p) => self.palette_key(p, key),
            Overlay::Prompt(p) => self.prompt_key(p, key),
            Overlay::Import(i) => self.import_key(i, key),
            Overlay::Env(e) => self.env_key(e, key),
            Overlay::Records(e) => self.records_key(e, key),
            Overlay::Keymap(e) => self.keymap_key(e, key),
        }
    }

    pub(super) fn report_key(&mut self, r: &mut Report, key: KeyEvent) -> bool {
        match key.code {
            // The first Esc clears the selection and stays; the second closes.
            KeyCode::Esc => {
                if r.viewer.selection.take().is_some() {
                    return true;
                }
                if let Some(m) = r.close_status.clone() {
                    self.set_status(m, StatusKind::Ok);
                }
                false
            }
            KeyCode::Enter | KeyCode::Char('q') => {
                if let Some(m) = r.close_status.clone() {
                    self.set_status(m, StatusKind::Ok);
                }
                false
            }
            KeyCode::Char('f') if r.value_preview && r.viewer.doc.is_json() => {
                let mode = if r.viewer.mode == ViewMode::Pretty {
                    ViewMode::Raw
                } else {
                    ViewMode::Pretty
                };
                r.viewer.set_mode(mode);
                true
            }
            KeyCode::Char('y') => {
                let text = r
                    .viewer
                    .selection_text()
                    .unwrap_or_else(|| r.copy_text.clone());
                self.clipboard.set(text, false);
                r.copied = true;
                self.set_status("copied (sent to the terminal clipboard)", StatusKind::Ok);
                true
            }
            // Shift+arrow extends the selection; the plain keys clear it
            // through move_cursor.
            KeyCode::Up if key.modifiers.contains(KeyModifiers::SHIFT) => {
                r.viewer.sel_step(0, -1);
                true
            }
            KeyCode::Down if key.modifiers.contains(KeyModifiers::SHIFT) => {
                r.viewer.sel_step(0, 1);
                true
            }
            KeyCode::Left if key.modifiers.contains(KeyModifiers::SHIFT) => {
                r.viewer.sel_step(-1, 0);
                true
            }
            KeyCode::Right if key.modifiers.contains(KeyModifiers::SHIFT) => {
                r.viewer.sel_step(1, 0);
                true
            }
            KeyCode::Up | KeyCode::Char('k') => {
                r.viewer.move_cursor(-1);
                true
            }
            KeyCode::Down | KeyCode::Char('j') => {
                r.viewer.move_cursor(1);
                true
            }
            KeyCode::PageUp => {
                r.viewer.page(-1);
                true
            }
            KeyCode::PageDown => {
                r.viewer.page(1);
                true
            }
            _ => true,
        }
    }

    pub(super) fn help_key(&mut self, h: &mut Help, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc => false,
            // The other section keeps the search.
            KeyCode::Tab | KeyCode::BackTab => {
                let back =
                    key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT);
                h.step(if back { -1 } else { 1 });
                true
            }
            KeyCode::Up => {
                h.viewer.move_cursor(-1);
                true
            }
            KeyCode::Down => {
                h.viewer.move_cursor(1);
                true
            }
            KeyCode::PageUp => {
                h.viewer.page(-1);
                true
            }
            KeyCode::PageDown => {
                h.viewer.page(1);
                true
            }
            KeyCode::F(1) => false,
            _ => {
                if h.filter.handle_key(&key, false, &mut self.clipboard) == Outcome::Changed {
                    let q = h.filter.text();
                    h.viewer.search(&q);
                }
                if key.code == KeyCode::Enter {
                    h.viewer.next_match(1);
                }
                true
            }
        }
    }

    pub(super) fn settings_key(&mut self, v: &mut SettingsView, key: KeyEvent) -> bool {
        let id = SETTINGS[v.sel].0;
        // A value being typed in place: Enter saves it, Esc gives it up.
        if let Some(ed) = &mut v.edit {
            match key.code {
                KeyCode::Esc => {
                    v.edit = None;
                    v.error = None;
                }
                KeyCode::Enter => match self.set_typed_setting(id, &ed.text()) {
                    Ok(()) => {
                        v.edit = None;
                        v.error = None;
                    }
                    Err(e) => v.error = Some(e),
                },
                _ => {
                    ed.handle_key(&key, false, &mut self.clipboard);
                    v.error = None;
                }
            }
            return true;
        }
        // F2 on a TLS path row opens the file picker.
        if self.dialog_action(&key) == Some(Action::DialogBrowse) && id.tls_path() {
            self.open_setting_file_picker(id);
            return false;
        }
        match key.code {
            KeyCode::Esc if !v.filter.text().is_empty() => {
                v.filter.set_text("");
                true
            }
            KeyCode::Esc => false,
            KeyCode::Up => {
                v.step(-1);
                true
            }
            KeyCode::Down => {
                v.step(1);
                true
            }
            KeyCode::PageUp => {
                v.step(-8);
                true
            }
            KeyCode::PageDown => {
                v.step(8);
                true
            }
            // Tab switches the file the changes go to.
            KeyCode::Tab | KeyCode::BackTab => {
                self.change_setting(SettingId::Scope, 1);
                true
            }
            KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Right | KeyCode::Left if id.typed() => {
                v.start_edit(self.setting_raw(id));
                true
            }
            KeyCode::Enter | KeyCode::Char(' ') if id.lists() => {
                self.open_setting_list(id);
                true
            }
            KeyCode::Left => {
                self.change_setting(id, -1);
                true
            }
            KeyCode::Right | KeyCode::Enter | KeyCode::Char(' ') => {
                self.change_setting(id, 1);
                true
            }
            _ => {
                if v.filter.handle_key(&key, false, &mut self.clipboard)
                    == crate::editor::Outcome::Changed
                {
                    v.clamp();
                }
                true
            }
        }
    }

    pub(super) fn confirm_key(&mut self, c: &mut Confirm, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc => {
                // Cancelling is an answer too: it is the last button, and
                // it restores whatever the dialog was guarding (an editor,
                // a tab).
                let action = c.action.clone();
                let cancel = c.buttons.len().saturating_sub(1);
                self.confirm(action, cancel);
                false
            }
            KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => {
                c.sel = crate::list::step(c.sel, -1, c.buttons.len());
                true
            }
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                c.sel = crate::list::step(c.sel, 1, c.buttons.len());
                true
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let (action, sel) = (c.action.clone(), c.sel);
                self.confirm(action, sel);
                false
            }
            KeyCode::Char('y') if c.buttons.len() == 2 => {
                let action = c.action.clone();
                self.confirm(action, 0);
                false
            }
            KeyCode::Char('s') if c.buttons.len() == 3 => {
                let action = c.action.clone();
                self.confirm(action, 0);
                false
            }
            KeyCode::Char('d') if c.buttons.len() == 3 => {
                let action = c.action.clone();
                self.confirm(action, 1);
                false
            }
            KeyCode::Char('n') if c.buttons.len() == 2 => {
                let action = c.action.clone();
                self.confirm(action, 1);
                false
            }
            _ => true,
        }
    }

    /// Keys of the "Close tabs?" dialog. Returns whether it stays open.
    pub(super) fn dirty_tabs_key(&mut self, d: &mut DirtyTabs, key: KeyEvent) -> bool {
        let last = d.rows.len().saturating_sub(1);
        let choice = |d: &mut DirtyTabs, c: TabChoice| {
            if let Some(r) = d.rows.get_mut(d.sel) {
                r.1 = c;
            }
        };
        // `Ctrl+S` confirms; the letters work without a modifier only, so
        // `Ctrl+D` does not discard.
        let plain = key
            .modifiers
            .intersection(KeyModifiers::CONTROL | KeyModifiers::ALT)
            .is_empty();
        if self.dialog_action(&key) == Some(Action::DialogConfirm)
            || matches!(key.code, KeyCode::Enter if plain)
        {
            let rows = std::mem::take(&mut d.rows);
            self.close_dirty_tabs(rows);
            return false;
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') if plain => d.sel = d.sel.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') if plain => d.sel = (d.sel + 1).min(last),
            KeyCode::Char('s') if plain => choice(d, TabChoice::Save),
            KeyCode::Char('d') if plain => choice(d, TabChoice::Discard),
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') if plain => {
                if let Some(r) = d.rows.get_mut(d.sel) {
                    r.1 = match r.1 {
                        TabChoice::Save => TabChoice::Discard,
                        TabChoice::Discard => TabChoice::Save,
                    };
                }
            }
            KeyCode::Esc => {
                self.set_status("staying: nothing was saved or discarded", StatusKind::Info);
                return false;
            }
            _ => {}
        }
        true
    }

    pub(super) fn picker_key(&mut self, p: &mut Picker, key: KeyEvent) -> bool {
        let keep = {
            let vis = p.visible();
            match key.code {
                KeyCode::Esc => {
                    match p.action {
                        // The env editor waits behind its file picker.
                        PickAction::EnvFile { .. } => {
                            if let Some(ed) = self.parked_env.take() {
                                self.overlay = Some(Overlay::Env(ed));
                            }
                        }
                        // The value window waits behind its "Copy as" picker.
                        PickAction::CopyAs => {
                            if let Some(r) = self.parked_report.take() {
                                self.overlay = Some(Overlay::Report(r));
                            }
                        }
                        // The preview goes; the theme in use comes back.
                        PickAction::EnvTheme => self.close_env_theme_picker(None),
                        PickAction::ThemeSave => self.overlay = self.parked_dialog.take(),
                        // The settings row the picker came from comes back.
                        PickAction::SettingFile { id, .. } => self.open_settings(id),
                        PickAction::Theme { settings } => {
                            let in_use = self.theme_name.clone();
                            self.show_theme(&in_use);
                            if settings {
                                self.open_settings(SettingId::Theme);
                            }
                        }
                        _ => {}
                    }
                    false
                }
                KeyCode::Up => {
                    p.sel = crate::list::step(p.sel, -1, vis.len());
                    true
                }
                KeyCode::Down => {
                    p.sel = crate::list::step(p.sel, 1, vis.len());
                    true
                }
                KeyCode::PageUp => {
                    p.sel = crate::list::page(p.sel, -1, 10, vis.len());
                    true
                }
                KeyCode::PageDown => {
                    p.sel = crate::list::page(p.sel, 1, 10, vis.len());
                    true
                }
                KeyCode::Enter if p.action == PickAction::ThemeSave && p.selected().is_none() => {
                    true
                }
                KeyCode::Enter => {
                    if let Some(i) = p.selected() {
                        let action = p.action.clone();
                        let item = p.items[i].clone();
                        let detail = p.details.get(i).cloned();
                        self.pick(action, i, &item, detail);
                    }
                    false
                }
                _ => {
                    if p.filter.handle_key(&key, false, &mut self.clipboard) == Outcome::Changed {
                        p.sel = 0;
                    }
                    true
                }
            }
        };
        if keep && let Some(name) = p.theme_preview(&self.project.config.ui.theme) {
            self.show_theme(&name);
        }
        keep
    }

    /// Puts `:<base> ` in the palette input so the argument can be typed.
    pub(super) fn prefill_command(p: &mut Palette, base: &str) {
        let mut input = TextEditor::single(&format!(":{base} "));
        input.move_to_end();
        p.input = input;
        p.sel = 0;
    }

    pub(super) fn palette_key(&mut self, p: &mut Palette, key: KeyEvent) -> bool {
        // The history keys come from the keymap (the `Palette` context).
        let chord = Chord::from_event(&key);
        match self.keymap.lookup(&[Ctx::Palette], self.vim, &[chord]) {
            Lookup::Action(Action::PaletteHistoryPrev) => return self.palette_history(p, -1),
            Lookup::Action(Action::PaletteHistoryNext) => return self.palette_history(p, 1),
            _ => {}
        }
        // Enter that closes the palette keeps the text in the history; Esc
        // does not.
        if key.code == KeyCode::Enter {
            let kept = self.palette_key_inner(p, key);
            if !kept {
                let t = p.input.text();
                self.remember_command(&t);
            }
            return kept;
        }
        self.palette_key_inner(p, key)
    }

    /// Shows the previous (`step` -1) or next entry of the command history
    /// in the input. The list filters by the recalled text, as if it had
    /// been typed, so the selection starts again at the first row. At the
    /// end, Ctrl+Down brings the draft back.
    fn palette_history(&mut self, p: &mut Palette, step: isize) -> bool {
        let Some(last) = self.command_history.len().checked_sub(1) else {
            return true;
        };
        let target = match p.history_pos {
            None if step < 0 => {
                p.draft = Some(p.input.text());
                p.history_pos = Some(last);
                Some(self.command_history[last].clone())
            }
            None => return true,
            Some(i) if step < 0 => {
                p.history_pos = Some(i.saturating_sub(1));
                Some(self.command_history[p.history_pos.unwrap_or(0)].clone())
            }
            Some(i) if i >= last => {
                p.history_pos = None;
                p.draft.take()
            }
            Some(i) => {
                p.history_pos = Some(i + 1);
                Some(self.command_history[i + 1].clone())
            }
        };
        if let Some(t) = target {
            let mut input = TextEditor::single(&t);
            input.move_to_end();
            p.input = input;
            p.sel = 0;
            p.armed = !t.trim().is_empty();
            self.schedule_search(&p.input.text());
        }
        true
    }

    fn palette_key_inner(&mut self, p: &mut Palette, key: KeyEvent) -> bool {
        {
            let vis = p.visible();
            match key.code {
                KeyCode::Esc => false,
                KeyCode::Up => {
                    p.sel = crate::list::step(p.sel, -1, vis.len());
                    p.armed = true;
                    true
                }
                KeyCode::Down | KeyCode::Tab => {
                    // The first move highlights the first row.
                    if p.armed {
                        p.sel = crate::list::step(p.sel, 1, vis.len());
                    }
                    p.armed = true;
                    true
                }
                KeyCode::Enter if !p.armed => true,
                KeyCode::Enter => {
                    let text = p.input.text();
                    let t = text.trim();
                    if t.starts_with(':')
                        && let Some(i) = vis.get(p.sel)
                    {
                        match &p.items[*i].0 {
                            PaletteItem::Env(e) => {
                                let e = e.clone();
                                self.set_env(e);
                                return false;
                            }
                            PaletteItem::Theme(n) => {
                                let n = n.clone();
                                self.theme_command(&n);
                                return false;
                            }
                            _ => {}
                        }
                    }
                    if t.starts_with(':') {
                        // A full command with arguments runs as typed; otherwise the selection.
                        let typed_word = t
                            .trim_start_matches(':')
                            .split_whitespace()
                            .next()
                            .unwrap_or("");
                        let exact = COMMANDS.iter().any(|(c, _)| {
                            c.trim_start_matches(':').split_whitespace().next() == Some(typed_word)
                        });
                        if exact || vis.is_empty() {
                            self.run_command(t);
                        } else if let Some(i) = vis.get(p.sel)
                            && let PaletteItem::Command(c, _) = p.items[*i].0
                        {
                            let (base, _) = command_base(c);
                            if c.contains('<') || c.contains('[') {
                                Self::prefill_command(p, base);
                                return true;
                            }
                            self.run_command(base);
                        }
                        return false;
                    }
                    if let Some(i) = vis.get(p.sel) {
                        let item = p.items[*i].0.clone();
                        let inert = p.inert.contains(i);
                        match item {
                            PaletteItem::Action(a) if inert => {
                                // A dim row does nothing: say so and close.
                                self.set_status(
                                    format!("{} does not apply now.", a.description()),
                                    StatusKind::Warn,
                                );
                            }
                            PaletteItem::Action(a) => self.dispatch(a),
                            PaletteItem::Open(rel) => {
                                self.tree.select_rel(&rel);
                                self.open_request(&rel);
                            }
                            PaletteItem::History { index, ts, target } => {
                                self.open_history_entry(index, &ts, &target)
                            }
                            PaletteItem::Snippet(body) => self.insert_snippet(&body),
                            PaletteItem::SearchHit { index, .. } => self.open_search_hit(index),
                            PaletteItem::Env(e) => self.set_env(e),
                            PaletteItem::Theme(n) => self.theme_command(&n),
                            PaletteItem::Setting(id) => self.open_settings(id),
                            PaletteItem::Help(page) => {
                                let name = p.help[page].0.clone();
                                self.open_help_at(&name);
                            }
                            PaletteItem::Command(c, _) => {
                                // A command that needs an argument waits for it.
                                let (base, needs_arg) = command_base(c);
                                if needs_arg {
                                    Self::prefill_command(p, base);
                                    return true;
                                }
                                self.run_command(base);
                            }
                        }
                    }
                    false
                }
                _ => {
                    let out = p.input.handle_key(&key, false, &mut self.clipboard);
                    if out == Outcome::Changed {
                        p.sel = 0;
                        p.armed = !p.input.text().trim().is_empty();
                        // An edit leaves the history: the next Ctrl+Up keeps
                        // the edited text as the new draft.
                        p.history_pos = None;
                        p.draft = None;
                        self.schedule_search(&p.input.text());
                    }
                    // Backspace on an empty input closes the palette.
                    !(out == Outcome::Handled
                        && key.code == KeyCode::Backspace
                        && p.input.text().is_empty())
                }
            }
        }
    }

    pub(super) fn prompt_key(&mut self, p: &mut Prompt, key: KeyEvent) -> bool {
        {
            // The open option list of a choice row takes the keys first.
            if let Some(hl) = p.open {
                let n = p
                    .choices
                    .get(p.focus.wrapping_sub(1))
                    .map_or(0, |c| c.1.len());
                match key.code {
                    KeyCode::Up => p.open = Some((hl + n.max(1) - 1) % n.max(1)),
                    KeyCode::Down | KeyCode::Tab => p.open = Some((hl + 1) % n.max(1)),
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        if let Some(c) = p.choices.get_mut(p.focus - 1) {
                            c.2 = hl.min(n.saturating_sub(1));
                        }
                        p.open = None;
                        // Back to the name, so the next Enter confirms.
                        p.focus = 0;
                    }
                    KeyCode::Esc => p.open = None,
                    _ => {}
                }
                return true;
            }
            // `dialog_confirm` confirms from any row (Enter on a choice row
            // opens its list).
            if self.dialog_action(&key) == Some(Action::DialogConfirm) {
                return match self.prompt_ok(p) {
                    Ok(()) => false,
                    Err(e) => {
                        p.error = Some(e);
                        true
                    }
                };
            }
            match key.code {
                // A "new environment" prompt was opened from the env
                // editor, which is parked behind it: cancelling returns
                // to the editor with its changes intact.
                KeyCode::Esc => {
                    if let PromptAction::SaveAs { closing: true, .. } = p.action {
                        self.closing = None;
                    }
                    if matches!(p.action, PromptAction::NewEnv)
                        && let Some(ed) = self.parked_env.take()
                    {
                        self.overlay = Some(Overlay::Env(ed));
                    }
                    false
                }
                // Space opens a choice row's list; Enter always confirms.
                KeyCode::Char(' ') if p.focus > 0 => {
                    p.open = p.choices.get(p.focus - 1).map(|c| c.2);
                    true
                }
                KeyCode::Tab | KeyCode::Down if !p.choices.is_empty() => {
                    p.focus = (p.focus + 1) % (p.choices.len() + 1);
                    true
                }
                KeyCode::BackTab | KeyCode::Up if !p.choices.is_empty() => {
                    p.focus = (p.focus + p.choices.len()) % (p.choices.len() + 1);
                    true
                }
                KeyCode::Left | KeyCode::Right if p.focus > 0 => {
                    if let Some((_, opts, i)) = p.choices.get_mut(p.focus - 1) {
                        let dir: isize = if key.code == KeyCode::Left { -1 } else { 1 };
                        *i = crate::list::cycle(*i, dir, opts.len().max(1));
                    }
                    true
                }
                KeyCode::Enter => match self.prompt_ok(p) {
                    Ok(()) => false,
                    Err(e) => {
                        p.error = Some(e);
                        true
                    }
                },
                _ => {
                    if p.focus == 0 {
                        p.input.handle_key(&key, false, &mut self.clipboard);
                        p.error = None;
                        p.note = None;
                    }
                    true
                }
            }
        }
    }

    pub(super) fn import_key(&mut self, i: &mut Import, key: KeyEvent) -> bool {
        {
            let submit = self.dialog_action(&key) == Some(Action::DialogConfirm);
            if key.code == KeyCode::Esc {
                return false;
            }
            if submit {
                let text = i.input.text();
                return match self.do_import(&text) {
                    Ok(()) => false,
                    Err(e) => {
                        i.error = Some(e);
                        true
                    }
                };
            }
            if key.code == KeyCode::Tab && key.modifiers.is_empty() {
                if let Some(done) = self.complete_import_path(&i.input.text()) {
                    i.input.set_text(&done);
                    i.input.move_to_end();
                }
                return true;
            }
            i.input.handle_key(&key, false, &mut self.clipboard);
            i.error = None;
            true
        }
    }

    pub(super) fn env_key(&mut self, e: &mut EnvEditor, key: KeyEvent) -> bool {
        {
            if key.code == KeyCode::Esc {
                if e.dirty {
                    // Keep the editor open behind the confirm dialog.
                    let ed = std::mem::take(e);
                    self.parked_env = Some(ed);
                    self.overlay = Some(Overlay::Confirm(Confirm::new(
                        "Unsaved environment changes",
                        "Save the changes to this environment?",
                        vec!["Save".into(), "Discard".into(), "Cancel".into()],
                        ConfirmAction::EnvClose,
                    )));
                    return false;
                }
                return false;
            }
            let act = self.dialog_action(&key);
            let save = self.dialog_key(Action::DialogConfirm);
            if act == Some(Action::DialogConfirm) {
                let mut ed = std::mem::take(e);
                self.save_env_editor(&mut ed);
                *e = ed;
                return true;
            }
            if act == Some(Action::DialogNew) {
                // Creating an environment loads it into the editor: unsaved
                // edits would be lost, as when switching.
                if e.dirty {
                    e.error = Some(format!(
                        "save ({save}) or discard changes before creating one"
                    ));
                    return true;
                }
                let ed = std::mem::take(e);
                self.parked_env = Some(ed);
                self.prompt_new_env();
                return false;
            }
            if matches!(act, Some(Action::DialogPrevEnv | Action::DialogNextEnv)) {
                if e.dirty {
                    e.error = Some(format!("save ({save}) or discard changes before switching"));
                    return true;
                }
                let d: isize = if act == Some(Action::DialogPrevEnv) {
                    -1
                } else {
                    1
                };
                e.current = crate::list::cycle(e.current, d, e.envs.len());
                let mut ed = std::mem::take(e);
                self.load_env_into(&mut ed);
                *e = ed;
                return true;
            }
            let on_file =
                e.table.sel_col == 2 && e.selected_type() == Some(crate::overlay::env_editor::FILE);
            if act == Some(Action::DialogBrowse) {
                match e.focus {
                    EnvFocus::Production => {}
                    EnvFocus::Theme => {
                        let ed = std::mem::take(e);
                        self.open_env_theme_picker(ed);
                        return false;
                    }
                    EnvFocus::Dotenv => {
                        let ed = std::mem::take(e);
                        self.open_env_file_picker(ed);
                        return false;
                    }
                    EnvFocus::Table if on_file => {
                        let ed = std::mem::take(e);
                        self.open_env_file_picker(ed);
                        return false;
                    }
                    EnvFocus::Table => {}
                }
            }
            match e.focus {
                EnvFocus::Production => return self.env_production_key(e, key),
                EnvFocus::Theme => return self.env_theme_key(e, key),
                EnvFocus::Dotenv => {
                    self.env_dotenv_key(e, key);
                    return true;
                }
                EnvFocus::Table => {}
            }
            if act == Some(Action::DialogDelete) {
                if e.table.delete_row() {
                    e.dirty = true;
                }
                return true;
            }
            if key.code == KeyCode::Enter {
                e.table.next_cell();
                return true;
            }
            match e.table.handle_key(&key, false, &mut self.clipboard) {
                // Up on the first row goes to the `.env` file line.
                TableOutcome::ExitUp => {
                    e.focus = EnvFocus::Dotenv;
                    e.dotenv.move_to_end();
                }
                TableOutcome::Changed => {
                    e.dirty = true;
                    // A new type changes what the row's cells mean.
                    if e.table.sel_col == 1 {
                        self.refresh_env_rows(e);
                    }
                }
                TableOutcome::Leave => return false,
                _ => {}
            }
            true
        }
    }

    /// A key on the Production line of the environment editor.
    fn env_production_key(&mut self, e: &mut EnvEditor, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Tab | KeyCode::Down => {
                if e.has_theme() {
                    e.focus = EnvFocus::Theme;
                } else {
                    e.focus = EnvFocus::Dotenv;
                    e.dotenv.move_to_end();
                }
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Enter | KeyCode::Char(' ') => {
                e.production = !e.production;
                e.dirty = true;
            }
            _ => {}
        }
        true
    }

    /// A key on the `.env` file line of the environment editor. Tab
    /// completes the path; when there is nothing to complete, Tab, Down and
    /// Enter go to the table.
    fn env_dotenv_key(&mut self, e: &mut EnvEditor, key: KeyEvent) {
        let text = e.dotenv.text();
        let done = match key.code {
            KeyCode::Tab if key.modifiers.is_empty() => {
                super::import_export::complete_path(&text, |t| {
                    sendito_store::env::expand(&self.project.root, t)
                })
                .filter(|d| *d != text)
            }
            _ => None,
        };
        if let Some(done) = done {
            e.dotenv.set_text(&done);
            e.dotenv.move_to_end();
        } else if matches!(key.code, KeyCode::Tab | KeyCode::Down | KeyCode::Enter) {
            e.focus = EnvFocus::Table;
            return;
        } else if key.code == KeyCode::Up {
            if e.has_theme() {
                e.focus = EnvFocus::Theme;
                return;
            } else if e.has_production() {
                e.focus = EnvFocus::Production;
                return;
            }
        } else {
            e.dotenv.handle_key(&key, false, &mut self.clipboard);
        }
        if e.dotenv.text() != text {
            e.dirty = true;
            self.refresh_env_rows(e);
        }
    }

    /// A key on the Theme line of the environment editor, a choice row as
    /// in Settings: ← → change the theme, Space and Enter list the themes,
    /// Tab and Down go to the `.env` file line.
    fn env_theme_key(&mut self, e: &mut EnvEditor, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Tab | KeyCode::Down => {
                e.focus = EnvFocus::Dotenv;
                e.dotenv.move_to_end();
            }
            KeyCode::Left | KeyCode::Right => {
                let d = if key.code == KeyCode::Left { -1 } else { 1 };
                if e.step_theme(&self.themes.names(), d) {
                    e.dirty = true;
                    e.theme_status = self.env_theme_status(e);
                }
            }
            KeyCode::Up if e.has_production() => {
                e.focus = EnvFocus::Production;
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let ed = std::mem::take(e);
                self.open_env_theme_picker(ed);
                return false;
            }
            _ => {}
        }
        true
    }
}
