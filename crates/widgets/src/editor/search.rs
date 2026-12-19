//! Search and replace inside a multi-line editor: `Ctrl+F` opens the bar,
//! `/` does too in vim normal mode.

use super::*;

/// The search bar of a multi-line editor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchBar {
    pub query: String,
    pub replace: String,
    /// Match the case (`Alt+C`); off: the case is ignored.
    pub case: bool,
    /// Show the replace field (`Ctrl+R`).
    pub with_replace: bool,
    /// Typed text goes to the replace field (`Tab`).
    pub on_replace: bool,
    /// The match under the cursor, as the last search left it.
    pub current: Option<(Pos, Pos)>,
    /// How many matches the query has in the text.
    pub count: usize,
}

/// Case folding for a search: the first char of the lowercase form.
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

impl TextEditor {
    /// Opens the search bar. Single-line editors have none.
    pub fn open_search(&mut self) {
        if self.single_line {
            return;
        }
        let bar = self.search.take().unwrap_or_default();
        self.search = Some(bar);
        self.search_step();
    }

    /// Closes the search bar; the cursor stays on the last match.
    pub fn close_search(&mut self) {
        self.search = None;
    }

    /// The char columns of the matches of the query in `row`, in order.
    pub(super) fn search_matches_in(&self, row: usize) -> Vec<(usize, usize)> {
        let Some(bar) = &self.search else {
            return Vec::new();
        };
        matches_in(&self.lines[row], &bar.query, bar.case)
    }

    /// Reads the query again: the count, then the first match from the
    /// cursor. Called after the query, the case or the text changed.
    fn search_step(&mut self) {
        let Some((query, case)) = self.search.as_ref().map(|b| (b.query.clone(), b.case)) else {
            return;
        };
        if query.is_empty() {
            if let Some(bar) = self.search.as_mut() {
                bar.current = None;
                bar.count = 0;
            }
            return;
        }
        let count = self.match_count(&query, case);
        // The search starts at the match under the cursor, so that a query
        // that changes keeps that match when it still matches.
        let from = self
            .search
            .as_ref()
            .and_then(|b| b.current)
            .map(|(s, _)| s)
            .unwrap_or(self.cursor);
        let found = self.find_from(&query, case, from, true);
        if let Some(bar) = self.search.as_mut() {
            bar.count = count;
            bar.current = found;
        }
        if let Some(m) = found {
            self.go_to_match(m);
        }
    }

    /// Counts the matches of the query in the text.
    fn search_count(&mut self) {
        if let Some((query, case)) = self.search.as_ref().map(|b| (b.query.clone(), b.case)) {
            let count = self.match_count(&query, case);
            if let Some(bar) = self.search.as_mut() {
                bar.count = count;
            }
        }
    }

    /// How many times `query` occurs in the text.
    fn match_count(&self, query: &str, case: bool) -> usize {
        self.lines
            .iter()
            .map(|l| matches_in(l, query, case).len())
            .sum()
    }

    /// The next match at or after `from`, wrapping around when `wrap`.
    /// A match that starts at `from` counts.
    fn find_from(&self, query: &str, case: bool, from: Pos, wrap: bool) -> Option<(Pos, Pos)> {
        self.find_from_skipping(query, case, from, wrap, None)
    }

    /// Like `find_from`, but skips matches that overlap `skip`.
    fn find_from_skipping(
        &self,
        query: &str,
        case: bool,
        from: Pos,
        wrap: bool,
        skip: Option<(Pos, Pos)>,
    ) -> Option<(Pos, Pos)> {
        if query.is_empty() {
            return None;
        }
        let rows = self.lines.len();
        for i in 0..=rows {
            let row = from.row + i;
            if row >= rows && !wrap {
                break;
            }
            let row = row % rows;
            let col = if i == 0 { from.col } else { 0 };
            if let Some((s, e)) =
                matches_in(&self.lines[row], query, case)
                    .into_iter()
                    .find(|(s, e)| {
                        *s >= col
                            && skip.is_none_or(|(a, b)| {
                                !(Pos { row, col: *s } < b && a < Pos { row, col: *e })
                            })
                    })
            {
                return Some((Pos { row, col: s }, Pos { row, col: e }));
            }
        }
        None
    }

    /// The previous match, the one before the match under the cursor.
    fn find_prev(&self, query: &str, case: bool) -> Option<(Pos, Pos)> {
        if query.is_empty() {
            return None;
        }
        let rows = self.lines.len();
        let start = match self.search.as_ref().and_then(|b| b.current) {
            Some((s, _)) => s,
            None => self.cursor,
        };
        for i in 0..=rows {
            let row = (start.row + rows - i) % rows;
            let col = if i == 0 { start.col } else { usize::MAX };
            if let Some((s, e)) = matches_in(&self.lines[row], query, case)
                .into_iter()
                .rev()
                .find(|(s, _)| *s < col)
            {
                return Some((Pos { row, col: s }, Pos { row, col: e }));
            }
        }
        None
    }

    /// Moves to a match: the cursor goes to its end (so the next search
    /// starts after it) and the match becomes the selection.
    fn go_to_match(&mut self, m: (Pos, Pos)) {
        let (s, e) = m;
        self.cursor = e;
        self.anchor = Some(s);
        self.typing = false;
        self.preferred_col = None;
        if let Some(bar) = self.search.as_mut() {
            bar.current = Some(m);
        }
    }

    /// A key while the bar is open.
    pub(super) fn handle_search_key(&mut self, key: &KeyEvent, cb: &mut Clipboard) -> Outcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let mut changed = false;
        match key.code {
            KeyCode::Esc => {
                self.close_search();
                self.anchor = None;
                return Outcome::Handled;
            }
            KeyCode::Enter => {
                self.search_next(!shift);
                return Outcome::Handled;
            }
            KeyCode::Tab => {
                if let Some(bar) = self.search.as_mut() {
                    bar.on_replace = if shift {
                        false
                    } else {
                        bar.with_replace && !bar.on_replace
                    };
                }
                return Outcome::Handled;
            }
            KeyCode::Char('f') if ctrl => {
                if let Some(bar) = self.search.as_mut() {
                    bar.on_replace = false;
                }
                return Outcome::Handled;
            }
            KeyCode::Char('r') if ctrl && !alt => {
                if let Some(bar) = self.search.as_mut() {
                    bar.with_replace = !bar.with_replace;
                    bar.on_replace = bar.with_replace;
                }
                return Outcome::Handled;
            }
            KeyCode::Char('c') if alt => {
                if let Some(bar) = self.search.as_mut() {
                    bar.case = !bar.case;
                }
                self.search_step();
                return Outcome::Handled;
            }
            KeyCode::Char('r') if alt => {
                let n = self.search_replace(false);
                return if n > 0 {
                    Outcome::Changed
                } else {
                    Outcome::Handled
                };
            }
            KeyCode::Char('a') if alt => {
                let n = self.search_replace(true);
                return if n > 0 {
                    Outcome::Changed
                } else {
                    Outcome::Handled
                };
            }
            KeyCode::Char('z') if ctrl => {
                let r = self.undo();
                self.search_step();
                return if r {
                    Outcome::Changed
                } else {
                    Outcome::Handled
                };
            }
            KeyCode::Char('y') if ctrl => {
                let r = self.redo();
                self.search_step();
                return if r {
                    Outcome::Changed
                } else {
                    Outcome::Handled
                };
            }
            KeyCode::Backspace => {
                if let Some(bar) = self.search.as_mut() {
                    let field = if bar.on_replace {
                        &mut bar.replace
                    } else {
                        &mut bar.query
                    };
                    field.pop();
                    changed = !bar.on_replace;
                }
            }
            KeyCode::Char('v') if ctrl => {
                let text: String = cb.text.chars().filter(|c| !c.is_control()).collect();
                if let Some(bar) = self.search.as_mut() {
                    let field = if bar.on_replace {
                        &mut bar.replace
                    } else {
                        &mut bar.query
                    };
                    field.push_str(&text);
                    changed = !bar.on_replace;
                }
            }
            KeyCode::Char(c) if !ctrl => {
                if let Some(bar) = self.search.as_mut() {
                    let field = if bar.on_replace {
                        &mut bar.replace
                    } else {
                        &mut bar.query
                    };
                    field.push(c);
                    changed = !bar.on_replace;
                }
            }
            _ => return Outcome::Ignored,
        }
        if changed {
            self.search_step();
        }
        Outcome::Handled
    }

    /// Goes to the next match (or the previous one) from the cursor.
    fn search_next(&mut self, forward: bool) {
        let Some((query, case)) = self.search.as_ref().map(|b| (b.query.clone(), b.case)) else {
            return;
        };
        // The cursor sits at the end of the current match: the next search
        // starts there, the previous one before the match's start.
        let m = if forward {
            self.find_from(&query, case, self.cursor, true)
        } else {
            self.find_prev(&query, case)
        };
        if let Some(m) = m {
            self.go_to_match(m);
        }
    }

    /// Replaces the match under the cursor (`Alt+R`) or every match
    /// (`Alt+A`), as one undo step. Returns how many were replaced.
    fn search_replace(&mut self, all: bool) -> usize {
        let Some(bar) = self.search.clone() else {
            return 0;
        };
        if bar.query.is_empty() || self.read_only {
            return 0;
        }
        if !all {
            let Some((s, e)) = bar.current else {
                return 0;
            };
            self.replace_span(s, e, &bar.replace);
            let end = self.cursor;
            self.search_count();
            let wrap = matches_in(&bar.replace, &bar.query, bar.case).is_empty();
            self.search_next_from(s, end, wrap);
            return 1;
        }
        self.snapshot();
        let mut n = 0;
        for line in &mut self.lines {
            let (text, count) = replace_in(line, &bar.query, &bar.replace, bar.case);
            *line = text;
            n += count;
        }
        self.anchor = None;
        self.clamp();
        self.typing = false;
        self.search_step();
        n
    }

    /// The next match after a replace: from the cursor, wrapping around
    /// when the replacement cannot match the query. A match inside the
    /// replacement is skipped.
    fn search_next_from(&mut self, replaced_start: Pos, from: Pos, wrap: bool) {
        let Some((query, case)) = self.search.as_ref().map(|b| (b.query.clone(), b.case)) else {
            return;
        };
        let skip = Some((replaced_start, from));
        if let Some(m) = self.find_from_skipping(&query, case, from, false, skip) {
            self.go_to_match(m);
        } else if wrap
            && let Some(m) = self.find_from_skipping(&query, case, Pos::default(), false, skip)
        {
            self.go_to_match(m);
        } else if let Some(bar) = self.search.as_mut() {
            bar.current = None;
        }
    }
}

/// The char columns `[start, end)` of the matches of `query` in `line`.
fn matches_in(line: &str, query: &str, case: bool) -> Vec<(usize, usize)> {
    let chars: Vec<char> = line.chars().collect();
    let q: Vec<char> = query.chars().collect();
    let mut out = Vec::new();
    if q.is_empty() || chars.len() < q.len() {
        return out;
    }
    let mut s = 0;
    while s <= chars.len() - q.len() {
        let hits = q.iter().enumerate().all(|(i, qc)| {
            let lc = chars[s + i];
            if case {
                lc == *qc
            } else {
                fold(lc) == fold(*qc)
            }
        });
        if hits {
            out.push((s, s + q.len()));
            s += q.len();
        } else {
            s += 1;
        }
    }
    out
}

/// `line` with every match of `query` replaced, and how many.
fn replace_in(line: &str, query: &str, replace: &str, case: bool) -> (String, usize) {
    let spans = matches_in(line, query, case);
    if spans.is_empty() {
        return (line.to_string(), 0);
    }
    let mut out = String::new();
    let mut chars = line.chars();
    let mut col = 0;
    for (s, e) in &spans {
        for c in chars.by_ref().take(s - col) {
            out.push(c);
        }
        out.push_str(replace);
        for _ in 0..e - s {
            chars.next();
        }
        col = *e;
    }
    out.extend(chars);
    let n = spans.len();
    (out, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_next_and_previous_with_wrap() {
        let mut e = TextEditor::multi("alpha beta\nalpha gamma\n");
        e.open_search();
        e.search.as_mut().unwrap().query = "ALPHA".into();
        e.search_step();
        let bar = e.search.as_ref().unwrap();
        assert_eq!(bar.count, 2);
        assert_eq!(
            bar.current,
            Some((Pos { row: 0, col: 0 }, Pos { row: 0, col: 5 }))
        );
        e.search_next(true);
        let bar = e.search.as_ref().unwrap();
        assert_eq!(
            bar.current,
            Some((Pos { row: 1, col: 0 }, Pos { row: 1, col: 5 }))
        );
        e.search_next(true);
        assert_eq!(
            e.search.as_ref().unwrap().current,
            Some((Pos { row: 0, col: 0 }, Pos { row: 0, col: 5 }))
        );
        e.search_next(false);
        assert_eq!(
            e.search.as_ref().unwrap().current,
            Some((Pos { row: 1, col: 0 }, Pos { row: 1, col: 5 }))
        );
        assert_eq!(e.selected_text().as_deref(), Some("alpha"));
    }

    #[test]
    fn replace_one_and_all_count_and_undo_as_one_step() {
        let mut e = TextEditor::multi("x = a; y = a;\nz = a;\n");
        e.open_search();
        let bar = e.search.as_mut().unwrap();
        bar.query = "a".into();
        bar.replace = "bb".into();
        bar.with_replace = true;
        e.search_step();
        assert_eq!(e.search.as_ref().unwrap().count, 3);
        assert_eq!(e.search_replace(false), 1);
        assert_eq!(e.lines()[0], "x = bb; y = a;");
        // The next match is selected.
        assert_eq!(e.selected_text().as_deref(), Some("a"));
        assert_eq!(e.search_replace(true), 2);
        assert_eq!(e.text(), "x = bb; y = bb;\nz = bb;\n");
        // One undo step for replace all, one for the single replace.
        assert!(e.undo());
        assert_eq!(e.text(), "x = bb; y = a;\nz = a;\n");
        assert!(e.undo());
        assert_eq!(e.text(), "x = a; y = a;\nz = a;\n");
        assert!(!e.undo());
    }

    #[test]
    fn a_replacement_that_matches_the_query_does_not_loop() {
        let mut e = TextEditor::multi("aa aa");
        e.open_search();
        let bar = e.search.as_mut().unwrap();
        bar.query = "aa".into();
        bar.replace = "aa!".into();
        e.search_step();
        assert_eq!(e.search_replace(false), 1);
        assert_eq!(e.text(), "aa! aa");
        assert_eq!(
            e.search.as_ref().unwrap().current,
            Some((Pos { row: 0, col: 4 }, Pos { row: 0, col: 6 }))
        );
        // The last match: the replacement contains the query, so the search
        // does not wrap into it.
        assert_eq!(e.search_replace(false), 1);
        assert_eq!(e.text(), "aa! aa!");
        assert_eq!(e.search.as_ref().unwrap().current, None);
        assert_eq!(e.search_replace(false), 0);
        assert_eq!(e.text(), "aa! aa!");
    }

    #[test]
    fn replacing_a_later_match_wraps_to_an_unreplaced_one() {
        let mut e = TextEditor::multi("aa bb aa");
        e.open_search();
        let bar = e.search.as_mut().unwrap();
        bar.query = "aa".into();
        bar.replace = "b".into();
        e.search_step();
        e.search_next(true);
        assert_eq!(e.search_replace(false), 1);
        assert_eq!(e.text(), "aa bb b");
        assert_eq!(
            e.search.as_ref().unwrap().current,
            Some((Pos { row: 0, col: 0 }, Pos { row: 0, col: 2 }))
        );
    }

    #[test]
    fn case_matching_and_unicode_folding() {
        let mut e = TextEditor::multi("Straße\nSTRASSE\n");
        e.open_search();
        let bar = e.search.as_mut().unwrap();
        bar.query = "straße".into();
        e.search_step();
        assert_eq!(e.search.as_ref().unwrap().count, 1);
        e.search.as_mut().unwrap().query = "STRASSE".into();
        e.search_step();
        assert_eq!(e.search.as_ref().unwrap().count, 1);
        assert_eq!(matches_in("İstanbul", "i", false), vec![(0, 1)]);
        assert_eq!(
            matches_in("İstanbul", "i", true),
            Vec::<(usize, usize)>::new()
        );
    }

    #[test]
    fn a_single_line_editor_has_no_search_bar() {
        let mut e = TextEditor::single("abc");
        e.open_search();
        assert!(e.search.is_none());
    }
}
