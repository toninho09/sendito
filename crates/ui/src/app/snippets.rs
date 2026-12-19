//! Saving the selected text as a snippet.

use super::*;
use crate::editor::Highlight;

const LANGS: &[&str] = &["json", "graphql", "lua", "text", "xml", "http", "md"];

impl App {
    pub(super) fn save_snippet_command(&mut self, arg: &str) {
        let field = self.tab().and_then(|t| t.current_field());
        let body_kind = self.tab().map(|t| t.ed.body_kind);
        let graphql_section = self.tab().map(|t| t.ed.graphql_section);
        let (body, highlight) = {
            let Some(editor) = self.focused_text() else {
                self.set_status("Focus a text field first.", StatusKind::Warn);
                return;
            };
            let Some(sel) = editor.selected_text().filter(|s| !s.is_empty()) else {
                self.set_status("Select text first.", StatusKind::Warn);
                return;
            };
            (sel, editor.highlight)
        };
        let default_lang = match field {
            Some(Field::ScriptCode) => "lua",
            Some(Field::Description) => "md",
            Some(Field::BodyText)
                if body_kind == Some(BodyKind::GraphQL) && graphql_section == Some(0) =>
            {
                "graphql"
            }
            _ if highlight == Highlight::Json => "json",
            _ => "text",
        };
        let lang_at = LANGS.iter().position(|l| *l == default_lang).unwrap_or(0);
        let mut input = TextEditor::single(arg.trim()).with_placeholder("snippet name");
        input.move_to_end();
        let choices = vec![
            (
                "Language".to_string(),
                LANGS.iter().map(|s| s.to_string()).collect(),
                lang_at,
            ),
            (
                "Scope".to_string(),
                vec!["Project".to_string(), "Global".to_string()],
                0,
            ),
        ];
        self.overlay = Some(Overlay::Prompt(Prompt::new(
            "Save selection as snippet",
            "Name",
            input,
            choices,
            PromptAction::SaveSnippet { body },
        )));
    }
}
