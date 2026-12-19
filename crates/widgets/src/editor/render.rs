//! Drawing the editor, mouse placement and line highlighting.

use super::*;

impl TextEditor {
    /// Places the cursor from a click at (x, y) relative to the text area.
    pub fn click(&mut self, x: u16, y: u16, extend: bool) {
        let x = x.saturating_sub(self.last_gutter);
        let row = (self.scroll_row + y as usize).min(self.lines.len() - 1);
        let line = &self.lines[row];
        let target = self.scroll_col + x as usize;
        let mut w = 0usize;
        let mut col = 0usize;
        for ch in line.chars() {
            let cw = cell_width(ch);
            if w + cw > target {
                break;
            }
            w += cw;
            col += 1;
        }
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else if !matches!(self.vim, VimMode::Visual | VimMode::VisualLine) {
            self.anchor = None;
        }
        self.cursor = Pos { row, col };
        self.typing = false;
        self.preferred_col = None;
    }

    pub fn scroll_by(&mut self, delta: isize) {
        let max = self.lines.len().saturating_sub(1) as isize;
        self.scroll_row = (self.scroll_row as isize + delta).clamp(0, max) as usize;
    }

    pub(super) fn display_col(line: &str, col: usize) -> usize {
        line.chars().take(col).map(cell_width).sum()
    }

    /// Draws the editor into `area` and returns the cursor's screen position.
    pub fn render(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        focused: bool,
        is_defined: &dyn Fn(&str) -> bool,
    ) -> Option<(u16, u16)> {
        if area.width == 0 || area.height == 0 {
            return None;
        }
        // Line numbers: right-aligned, one space on each side.
        let gw: u16 = if self.gutter && !self.single_line && area.width > 12 {
            let digits = self.lines.len().to_string().len().max(2) as u16;
            digits + 2
        } else {
            0
        };
        self.last_gutter = gw;
        // The search bar takes the bottom rows.
        let bar_h = self.search.as_ref().map_or(0, |bar| {
            (1 + u16::from(bar.with_replace)).min(area.height - 1)
        });
        let full = Rect::new(
            area.x,
            area.y,
            area.width,
            area.height.saturating_sub(bar_h),
        );
        let bar = Rect::new(area.x, full.y + full.height, area.width, bar_h);
        let area = Rect::new(full.x + gw, full.y, full.width - gw, full.height);
        self.last_size = (area.width, area.height);
        let h = area.height as usize;
        let w = area.width as usize;
        // Keep the cursor visible.
        if self.cursor.row < self.scroll_row {
            self.scroll_row = self.cursor.row;
        } else if self.cursor.row >= self.scroll_row + h {
            self.scroll_row = self.cursor.row + 1 - h;
        }
        let ccol = Self::display_col(&self.lines[self.cursor.row], self.cursor.col);
        if ccol < self.scroll_col {
            self.scroll_col = ccol;
        } else if ccol >= self.scroll_col + w {
            self.scroll_col = ccol + 1 - w;
        }
        let base = theme.base();
        let empty = self.lines.len() == 1 && self.lines[0].is_empty();
        if empty && !self.placeholder.is_empty() {
            // With the cursor in the field, the hint starts one cell to the
            // right so the cursor does not cover its first letter.
            let off: u16 = if focused && w > 4 { 2 } else { 0 };
            buf.set_stringn(
                area.x + off,
                area.y,
                &self.placeholder,
                w.saturating_sub(off as usize),
                theme.dim().add_modifier(Modifier::ITALIC),
            );
        }
        let sel = self.selection();
        let fields = self.snippet_positions();
        let sel_style = theme.selected();
        // The current line stands out while the editor has focus.
        let line_bg = (focused && gw > 0 && !theme.mono).then_some(theme.surface_alt);
        for i in 0..h {
            let row = self.scroll_row + i;
            let y = area.y + i as u16;
            if gw > 0 {
                let is_cur = row == self.cursor.row;
                let num = if row < self.lines.len() {
                    format!("{:>w$} ", row + 1, w = (gw - 2) as usize)
                } else {
                    String::new()
                };
                let st = if is_cur && focused {
                    theme
                        .fg(theme.fg)
                        .patch(Style::default().bg(line_bg.unwrap_or(theme.surface)))
                } else {
                    theme.fg(theme.gutter)
                };
                buf.set_stringn(full.x, y, format!(" {num}"), gw as usize, st);
                if is_cur && let Some(bg) = line_bg {
                    for x in area.x..area.x + area.width {
                        if let Some(c) = buf.cell_mut((x, y)) {
                            c.set_bg(bg);
                        }
                    }
                }
            }
            if row >= self.lines.len() {
                continue;
            }
            let line = &self.lines[row];
            let mut styles = self.line_styles(line, theme, is_defined);
            // The check error underlines its piece of the text (row 0 only:
            // the jq bar). The span is byte offsets → char positions.
            if row == 0
                && let Some((bs, be)) = self.error_span
            {
                let (bs, be) = (bs.min(line.len()), be.min(line.len()).max(bs));
                let s = line[..bs].chars().count();
                let e = s + line[bs..be].chars().count();
                let bad = theme
                    .fg(theme.var_missing)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
                for st in styles.iter_mut().take(e).skip(s) {
                    *st = bad;
                }
            }
            let found = self.search_matches_in(row);
            let mut x = 0usize;
            for (ci, ch) in line.chars().enumerate() {
                let cw = cell_width(ch);
                if x + cw <= self.scroll_col {
                    x += cw;
                    continue;
                }
                let sx = x - self.scroll_col;
                if sx + cw > w {
                    break;
                }
                let mut st = styles.get(ci).copied().unwrap_or(base);
                if found.iter().any(|(s, e)| ci >= *s && ci < *e) {
                    st = st.patch(Style::default().bg(theme.search_bg));
                }
                let p = Pos { row, col: ci };
                if fields.iter().any(|(s, e)| p >= *s && p < *e) {
                    st = st.patch(theme.field());
                }
                if let Some((s, e)) = sel
                    && p >= s
                    && p < e
                {
                    st = st.patch(sel_style);
                }
                // Control characters never reach the terminal: an ESC in a
                // field could start an escape sequence there.
                let shown = if self.mask {
                    '•'
                } else if ch.is_control() {
                    ' '
                } else {
                    ch
                };
                if let Some(cell) = buf.cell_mut((area.x + sx as u16, y)) {
                    cell.set_char(shown).set_style(st);
                }
                x += cw;
            }
            // Show a selected line break as one highlighted cell.
            if let Some((s, e)) = sel {
                let p = Pos {
                    row,
                    col: char_len(line),
                };
                if p >= s && p < e && row < e.row {
                    let lw = Self::display_col(line, char_len(line));
                    if lw >= self.scroll_col
                        && lw - self.scroll_col < w
                        && let Some(cell) =
                            buf.cell_mut((area.x + (lw - self.scroll_col) as u16, y))
                    {
                        cell.set_style(sel_style);
                    }
                }
            }
        }
        if bar.height > 0 {
            let bar_cursor = self.draw_search(bar, buf, theme);
            if focused {
                return Some(bar_cursor);
            }
            return None;
        }
        if !focused {
            return None;
        }
        let cx = area.x + (ccol - self.scroll_col) as u16;
        let cy = area.y + (self.cursor.row - self.scroll_row) as u16;
        Some((cx, cy))
    }

    /// Draws the search bar in `area` and returns the cursor cell: the end
    /// of the field that takes the typing.
    fn draw_search(&self, area: Rect, buf: &mut Buffer, theme: &Theme) -> (u16, u16) {
        let Some(bar) = &self.search else {
            return (area.x, area.y);
        };
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                if let Some(c) = buf.cell_mut((x, y)) {
                    c.set_style(Style::default().bg(theme.surface_alt));
                }
            }
        }
        let on = theme.fg(theme.fg);
        let off = theme.dim();
        let matches = match bar.count {
            0 if bar.query.is_empty() => String::new(),
            0 => "no match".to_string(),
            1 => "1 match".to_string(),
            n => format!("{n} matches"),
        };
        // Row 1: the query, the match count, then the keys and their state.
        let on_query = !bar.on_replace;
        let mut x = Self::bar_text(buf, area, 0, " find: ", if on_query { on } else { off }, 0);
        x = Self::bar_text(buf, area, 0, &bar.query, theme.fg(theme.fg), x);
        let query_end = x;
        x = Self::bar_text(buf, area, 0, &format!("  {matches}"), off, x);
        let case_style = if bar.case { on } else { off };
        x = Self::bar_text(buf, area, 0, "  Alt+C case", case_style, x);
        x = Self::bar_text(buf, area, 0, "  Enter next", off, x);
        if !bar.with_replace {
            Self::bar_text(buf, area, 0, "  Ctrl+R replace", off, x);
        }
        let caret_x = |x: usize| area.x + x.min(usize::from(area.width - 1)) as u16;
        let mut cursor = (caret_x(query_end), area.y);
        // Row 2: the replacement and its keys.
        if bar.with_replace && area.height > 1 {
            let x0 = Self::bar_text(
                buf,
                area,
                1,
                " with: ",
                if bar.on_replace { on } else { off },
                0,
            );
            let x1 = Self::bar_text(buf, area, 1, &bar.replace, theme.fg(theme.fg), x0);
            Self::bar_text(buf, area, 1, "  Alt+R this  Alt+A all  Tab query", off, x1);
            if bar.on_replace {
                cursor = (caret_x(x1), area.y + 1);
            }
        }
        cursor
    }

    /// Writes `text` at `row` of the bar from column `x` (relative to the
    /// area), cut at the right edge. Returns the column after the text.
    fn bar_text(
        buf: &mut Buffer,
        area: Rect,
        row: u16,
        text: &str,
        style: Style,
        x: usize,
    ) -> usize {
        let w = area.width as usize;
        if x >= w {
            return w;
        }
        let shown: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(w - x)
            .collect();
        let (end, _) = buf.set_stringn(area.x + x as u16, area.y + row, &shown, w - x, style);
        usize::from(end - area.x)
    }

    pub(super) fn line_styles(
        &self,
        line: &str,
        theme: &Theme,
        is_defined: &dyn Fn(&str) -> bool,
    ) -> Vec<Style> {
        let base = theme.base();
        let n = char_len(line);
        let mut styles = vec![base; n];
        if self.highlight == Highlight::Url {
            for (s, e, st) in url_line_spans(line, theme) {
                for x in styles.iter_mut().take(e.min(n)).skip(s) {
                    *x = st;
                }
            }
        }
        if self.highlight == Highlight::Json {
            for (s, e, st) in json_line_spans(line, theme) {
                for x in styles.iter_mut().take(e.min(n)).skip(s) {
                    *x = st;
                }
            }
        }
        if line.contains("{{") {
            // Byte spans → char spans.
            for (span, name) in sendito_core::template::spans(line) {
                let s = line[..span.start].chars().count();
                let e = s + line[span.clone()].chars().count();
                let st = if is_defined(name) {
                    theme.fg(theme.var_ok).add_modifier(Modifier::BOLD)
                } else {
                    theme
                        .fg(theme.var_missing)
                        .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                };
                for x in styles.iter_mut().take(e.min(n)).skip(s) {
                    *x = st;
                }
            }
            let bad = theme
                .fg(theme.var_missing)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
            for span in sendito_core::template::empty_placeholders(line) {
                let s = line[..span.start].chars().count();
                let e = s + line[span].chars().count();
                for x in styles.iter_mut().take(e.min(n)).skip(s) {
                    *x = bad;
                }
            }
        }
        styles
    }
}

pub fn url_line_spans(line: &str, theme: &Theme) -> Vec<(usize, usize, Style)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let n = chars.len();
    let find = |from: usize, pat: &[char]| {
        (from..n.saturating_sub(pat.len() - 1)).find(|&i| chars[i..i + pat.len()] == *pat)
    };
    // "scheme://host" (or a leading {{base}} variable, left to the variable colors).
    let mut path_start = 0;
    if let Some(i) = find(0, &[':', '/', '/']) {
        let host_end = (i + 3..n)
            .find(|&j| matches!(chars[j], '/' | '?' | '#'))
            .unwrap_or(n);
        out.push((0, i + 3, theme.dim()));
        out.push((i + 3, host_end, theme.fg(theme.fg)));
        path_start = host_end;
    }
    let Some(q) = (path_start..n).find(|&j| chars[j] == '?') else {
        return out;
    };
    out.push((q, q + 1, theme.dim()));
    let mut i = q + 1;
    while i < n && chars[i] != '#' {
        let end = (i..n).find(|&j| matches!(chars[j], '&' | '#')).unwrap_or(n);
        match (i..end).find(|&j| chars[j] == '=') {
            Some(eq) => {
                out.push((i, eq, theme.fg(theme.json_key)));
                out.push((eq, eq + 1, theme.dim()));
                out.push((eq + 1, end, theme.fg(theme.json_str)));
            }
            None => out.push((i, end, theme.fg(theme.json_key))),
        }
        if end < n && chars[end] == '&' {
            out.push((end, end + 1, theme.dim()));
        }
        i = end + 1;
    }
    if let Some(h) = (q..n).find(|&j| chars[j] == '#') {
        out.push((h, n, theme.dim()));
    }
    out
}

/// Character spans (start, end, style) for JSON-ish syntax on one line.
pub fn json_line_spans(line: &str, theme: &Theme) -> Vec<(usize, usize, Style)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            let start = i;
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' {
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let end = i.min(chars.len());
            let mut j = end;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            let is_key = j < chars.len() && chars[j] == ':';
            out.push((
                start,
                end,
                theme.fg(if is_key {
                    theme.json_key
                } else {
                    theme.json_str
                }),
            ));
            continue;
        }
        if c == '-' || c.is_ascii_digit() {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_digit() || matches!(chars[i], '-' | '+' | '.' | 'e' | 'E'))
            {
                i += 1;
            }
            out.push((start, i, theme.fg(theme.json_num)));
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if matches!(word.as_str(), "true" | "false" | "null") {
                out.push((start, i, theme.fg(theme.json_lit)));
            }
            continue;
        }
        i += 1;
    }
    out
}

/// Screen columns of one character. A control character (a tab too) takes
/// one cell and is drawn as a space.
pub(super) fn cell_width(ch: char) -> usize {
    if ch.is_control() {
        1
    } else {
        ch.width().unwrap_or(0)
    }
}
