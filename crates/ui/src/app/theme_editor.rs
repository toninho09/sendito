use super::*;
use crate::overlay::theme_editor::ThemeEditor;
use crate::theme::{TOKENS, contrast_notes, parse_color};
use sendito_store::themes::ColorValue;

impl App {
    pub(super) fn open_theme_editor(&mut self, base: Option<&str>) {
        let base = base.unwrap_or(&self.theme_name);
        let Some(name) = self
            .themes
            .names()
            .into_iter()
            .find(|n| n.eq_ignore_ascii_case(base))
        else {
            self.set_status(format!("no theme named {base}"), StatusKind::Error);
            return;
        };
        let editor = ThemeEditor::new(self.themes.theme_full(&name));
        self.preview_theme_copy(&editor);
        self.overlay = Some(Overlay::ThemeEditor(Box::new(editor)));
    }

    pub(super) fn theme_editor_key(&mut self, e: &mut ThemeEditor, key: KeyEvent) -> bool {
        if self.dialog_action(&key) == Some(Action::DialogConfirm) {
            return !self.choose_theme_directory(e);
        }
        match key.code {
            KeyCode::Esc => {
                let name = self.theme_name.clone();
                self.show_theme(&name);
                return false;
            }
            KeyCode::Tab | KeyCode::BackTab => e.editing_name = !e.editing_name,
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => {
                let step = match key.code {
                    KeyCode::Up => -1,
                    KeyCode::Down => 1,
                    KeyCode::PageUp => -8,
                    _ => 8,
                };
                e.select(e.sel.saturating_add_signed(step));
                e.editing_name = false;
            }
            KeyCode::Enter => e.editing_name = false,
            _ if e.editing_name => {
                e.name.handle_key(&key, false, &mut self.clipboard);
                e.error = None;
            }
            _ => {
                if e.color.handle_key(&key, false, &mut self.clipboard) == Outcome::Changed {
                    self.read_theme_color(e);
                }
            }
        }
        true
    }

    pub(super) fn read_theme_color(&mut self, e: &mut ThemeEditor) -> bool {
        let text = e.color.text();
        let text = text.trim();
        let value = text
            .parse()
            .map_or_else(|_| ColorValue::Text(text.to_string()), ColorValue::Index);
        match parse_color(&value) {
            Ok(color) => {
                e.base.set_color(TOKENS[e.sel].0, color);
                e.problems = contrast_notes(&e.base);
                e.error = None;
                self.preview_theme_copy(e);
                true
            }
            Err(err) => {
                e.error = Some(err);
                false
            }
        }
    }

    fn preview_theme_copy(&mut self, e: &ThemeEditor) {
        if !no_color() {
            self.theme = e.base.clone().for_terminal();
        }
    }

    pub(super) fn overlay_theme_save(&mut self) {
        let Some(Overlay::ThemeEditor(mut e)) = self.overlay.take() else {
            return;
        };
        if !self.choose_theme_directory(&mut e) {
            self.overlay = Some(Overlay::ThemeEditor(e));
        }
    }

    fn choose_theme_directory(&mut self, e: &mut ThemeEditor) -> bool {
        if !self.read_theme_color(e) {
            return false;
        }
        let name = e.name.text();
        let name = name.trim();
        if let Err(err) = sendito_store::collection::validate_name(name) {
            e.error = Some(err.to_string());
            return false;
        }
        if self
            .themes
            .names()
            .iter()
            .any(|n| n.eq_ignore_ascii_case(name))
            || ["mono", "new", "reload"]
                .iter()
                .any(|n| name.eq_ignore_ascii_case(n))
            || name.starts_with("new ")
        {
            e.error = Some("choose a new theme name".into());
            return false;
        }
        let dirs = &self.project.theme_dirs;
        let paths = dirs
            .iter()
            .map(|dir| dir.join(format!("{name}.toml")).display().to_string())
            .collect();
        let scopes = (0..dirs.len())
            .map(|i| {
                if i + 1 == dirs.len() {
                    "Project"
                } else {
                    "Global"
                }
                .to_string()
            })
            .collect();
        // The editor keeps its inputs when the directory picker closes.
        self.parked_dialog = Some(Overlay::ThemeEditor(Box::new(e.clone())));
        self.overlay = Some(Overlay::Picker(Picker::new(
            "Save theme copy",
            scopes,
            paths,
            PickAction::ThemeSave,
            Some(dirs.len().saturating_sub(1)),
        )));
        true
    }

    pub(super) fn save_theme_copy(&mut self, index: usize) {
        let Some(Overlay::ThemeEditor(mut e)) = self.parked_dialog.take() else {
            return;
        };
        let name = e.name.text().trim().to_string();
        let Some(dir) = self.project.theme_dirs.get(index) else {
            self.overlay = Some(Overlay::ThemeEditor(e));
            return;
        };
        let path = dir.join(format!("{name}.toml"));
        if let Err(err) = sendito_store::themes::write_copy(&path, &e.base.copy_toml(&name)) {
            e.error = Some(format!("could not save theme: {err}"));
            self.overlay = Some(Overlay::ThemeEditor(e));
            return;
        }
        self.reload_themes();
        self.theme_command(&name);
        self.refresh_stamps();
    }
}
