use crate::editor::TextEditor;
use crate::theme::{TOKENS, Theme, color_toml, contrast_notes};

pub const COPY_THEME: &str = "New theme: copy of ";

#[derive(Clone)]
pub struct ThemeEditor {
    pub name: TextEditor,
    pub base: Theme,
    pub sel: usize,
    pub color: TextEditor,
    pub editing_name: bool,
    pub problems: Vec<String>,
    pub error: Option<String>,
}

impl ThemeEditor {
    pub fn new(base: Theme) -> Self {
        let mut editor = Self {
            name: TextEditor::single(&format!("my-{}", base.name)),
            problems: contrast_notes(&base),
            base,
            sel: 0,
            color: TextEditor::single(""),
            editing_name: true,
            error: None,
        };
        editor.select(0);
        editor.name.select_all();
        editor
    }

    pub fn select(&mut self, index: usize) {
        self.sel = index.min(TOKENS.len() - 1);
        let color = self
            .base
            .color(TOKENS[self.sel].0)
            .map(color_toml)
            .unwrap_or_default();
        self.color.set_text(color.trim_matches('"'));
        self.color.select_all();
        self.error = None;
    }
}
