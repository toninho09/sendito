//! Numbered fields in inserted snippets.

use super::*;

#[derive(Debug, Clone)]
pub(super) struct SnippetFields {
    fields: Vec<(u32, std::ops::Range<usize>)>,
    active: usize,
}

impl TextEditor {
    /// Whether the editor is visiting the numbered fields of an inserted snippet.
    pub fn snippet_active(&self) -> bool {
        self.snippet.is_some()
    }

    /// Inserts the snippet in one undo step. Fields use character offsets.
    pub fn insert_snippet(&mut self, text: &str, fields: Vec<(u32, std::ops::Range<usize>)>) {
        if self.read_only {
            return;
        }
        self.snippet = None;
        self.search = None;
        let start = self.selection().map_or(self.cursor, |(s, _)| s);
        let offset = self.text_offset(start);
        self.insert_str(text);
        let mut fields: Vec<_> = fields
            .into_iter()
            .map(|(n, r)| (n, r.start + offset..r.end + offset))
            .collect();
        if fields.is_empty() {
            return;
        }
        if !fields.iter().any(|(n, _)| *n == 0) {
            let end = self.text_offset(self.cursor);
            fields.push((0, end..end));
        }
        let active = (0..fields.len()).min_by_key(|i| field_order(fields[*i].0, *i));
        if let Some(active) = active {
            self.vim = VimMode::Insert;
            self.select_snippet_field(SnippetFields { fields, active });
        }
    }

    fn select_snippet_field(&mut self, fields: SnippetFields) {
        let (n, range) = &fields.fields[fields.active];
        self.cursor = self.offset_pos(range.end);
        self.typing = false;
        if *n == 0 {
            self.cursor = self.offset_pos(range.start);
            self.anchor = None;
            return;
        }
        self.anchor = Some(self.offset_pos(range.start));
        self.snippet = Some(Box::new(fields));
    }

    pub(super) fn snippet_key(&mut self, key: &KeyEvent) -> bool {
        if key.code == KeyCode::Esc {
            if self.snippet.take().is_some() {
                self.anchor = None;
            }
            return false;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            || !matches!(key.code, KeyCode::Tab | KeyCode::BackTab)
        {
            return false;
        }
        let Some(mut fields) = self.snippet.take() else {
            return false;
        };
        let key_for = |i: usize| field_order(fields.fields[i].0, i);
        let current = key_for(fields.active);
        let candidates = 0..fields.fields.len();
        let back = key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT);
        let next = if back {
            candidates
                .filter(|i| key_for(*i) < current)
                .max_by_key(|i| key_for(*i))
        } else {
            candidates
                .filter(|i| key_for(*i) > current)
                .min_by_key(|i| key_for(*i))
        };
        if let Some(i) = next {
            fields.active = i;
        }
        self.select_snippet_field(*fields);
        true
    }

    pub(super) fn snippet_positions(&self) -> Vec<(Pos, Pos)> {
        let Some(fields) = &self.snippet else {
            return Vec::new();
        };
        fields
            .fields
            .iter()
            .enumerate()
            .filter(|(i, (n, _))| *i != fields.active && *n != 0)
            .map(|(_, (_, range))| (self.offset_pos(range.start), self.offset_pos(range.end)))
            .collect()
    }

    pub(super) fn update_snippet(&mut self, mut fields: SnippetFields, before: &str) {
        let after = self.text();
        let r = fields.fields[fields.active].1.clone();
        let prefix = &before[..char_to_byte(before, r.start)];
        let suffix = &before[char_to_byte(before, r.end)..];
        if after.len() < prefix.len() + suffix.len()
            || !after.starts_with(prefix)
            || !after.ends_with(suffix)
        {
            return;
        }
        let len = char_len(&after[prefix.len()..after.len() - suffix.len()]);
        let delta = len as isize - (r.end - r.start) as isize;
        fields.fields[fields.active].1.end = r.start + len;
        for (_, r) in &mut fields.fields[fields.active + 1..] {
            r.start = r.start.saturating_add_signed(delta);
            r.end = r.end.saturating_add_signed(delta);
        }
        self.snippet = Some(Box::new(fields));
    }

    fn text_offset(&self, p: Pos) -> usize {
        self.lines[..p.row]
            .iter()
            .map(|s| char_len(s) + 1)
            .sum::<usize>()
            + p.col
    }

    fn offset_pos(&self, mut offset: usize) -> Pos {
        for (row, text) in self.lines.iter().enumerate() {
            let len = char_len(text);
            if offset <= len {
                return Pos { row, col: offset };
            }
            offset -= len + 1;
        }
        let row = self.lines.len() - 1;
        Pos {
            row,
            col: char_len(&self.lines[row]),
        }
    }
}

fn field_order(n: u32, i: usize) -> (bool, u32, usize) {
    (n == 0, n, i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_follow_edits_and_tab_ends_at_zero() {
        let mut e = TextEditor::multi("");
        e.insert_snippet("aa bb tail", vec![(1, 0..2), (2, 3..5), (0, 5..5)]);
        assert_eq!(e.selected_text().as_deref(), Some("aa"));
        e.insert_str("é");
        assert!(e.snippet_key(&KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
        assert_eq!(e.selected_text().as_deref(), Some("bb"));
        assert!(e.snippet_key(&KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
        assert_eq!(e.cursor.col, 4);
        assert!(e.snippet.is_none());
        assert!(e.undo());
        assert!(e.undo());
        assert_eq!(e.text(), "");
    }
}
