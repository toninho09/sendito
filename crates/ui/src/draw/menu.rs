//! The menu of the right button: a box at the pointer with the commands of the
//! pane or the dialog under it, one per row with its key, the global commands
//! under the title of their group. It is drawn over the panes and over a
//! dialog.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

use super::dialog::popup;
use super::kit::{Btn, button_style, put};
use crate::app::{App, Hit, MenuRow};
use crate::keymap::{Action, short_keys};
use crate::theme::Theme;

const FOOTER: &str = " ↑↓ choose   Esc close ";
const MIN_WIDTH: u16 = 20;
/// The rows a menu shows at most; the other rows scroll into view.
const MAX_SHOWN: usize = 18;

pub(super) fn draw_context_menu(app: &mut App, buf: &mut Buffer, body: Rect, theme: &Theme) {
    let Some(menu) = app.menu.as_ref() else {
        return;
    };
    if menu.rows.is_empty() {
        return;
    }
    // Each row: the keys of the command in the context of the menu and its
    // label, or only the title of a group.
    let vim = app.vim;
    let rows: Vec<(Option<String>, &str)> = menu
        .rows
        .iter()
        .map(|r| match r {
            MenuRow::Group(title) => (None, *title),
            MenuRow::Command(a, label) => (
                Some(short_keys(&app.keymap.hint_in(menu.ctx, *a, vim))),
                *label,
            ),
        })
        .collect();
    let count = rows.len();
    let commands: Vec<Option<Action>> = (0..count).map(|i| menu.command(i)).collect();
    let shown = count
        .min(MAX_SHOWN)
        .min(body.height.saturating_sub(3).max(1) as usize);
    // The footer says how many rows are out of view.
    let footer = match count - shown {
        0 => FOOTER.to_owned(),
        hidden => format!(" ↑↓ choose   {hidden} more   Esc close "),
    };
    let (at, sel, title) = (menu.at, menu.sel, menu.title.as_str());
    let key_w = rows
        .iter()
        .filter_map(|(k, _)| k.as_ref())
        .map(|k| k.width())
        .max()
        .unwrap_or(0);
    let inner_w = rows
        .iter()
        .filter_map(|(k, label)| k.as_ref().map(|_| key_w + 2 + label.width()))
        .max()
        .unwrap_or(0)
        .max(title.width());
    // Inside: 2 columns of padding on each side, a blank row under the title
    // and the footer row.
    let w = ((inner_w + 6) as u16)
        .max(footer.width() as u16 + 2)
        .max(MIN_WIDTH)
        .min(body.width.saturating_sub(2));
    let h = (shown as u16 + 3).min(body.height);
    // At the pointer, inside the body.
    let x = (at.0 + 1).min(body.x + body.width.saturating_sub(w + 1));
    let y = (at.1 + 1).min(body.y + body.height.saturating_sub(h));
    let rect = Rect::new(x, y, w, h);
    let fill = theme.overlay();
    let inner = popup(buf, rect, body, fill, theme);
    put(
        buf,
        rect.x + 2,
        rect.y,
        &format!(" {title} "),
        w.saturating_sub(4),
        theme.bold(theme.dialog_accent()),
    );
    let fx = (rect.x + w).saturating_sub(footer.width() as u16 + 2);
    put(
        buf,
        fx,
        rect.y + h - 1,
        &footer,
        footer.width() as u16,
        theme.dialog_dim(),
    );
    // The menu takes clicks over its whole box, so they do not fall through.
    app.hits.push((rect, Hit::Menu(None)));
    // The window of rows follows the selection.
    let start = sel
        .saturating_add(1)
        .saturating_sub(shown)
        .min(count - shown);
    let maxy = inner.y + inner.height;
    for (i, (key, label)) in rows.iter().enumerate().skip(start).take(shown) {
        let ry = inner.y + 1 + (i - start) as u16;
        if ry >= maxy {
            break;
        }
        let (text, style) = match key {
            None => (label.to_string(), theme.bold(theme.on_overlay(theme.title))),
            Some(key) => (
                format!("{key:>key_w$}  {label}"),
                button_style(Btn::Primary, i == sel, theme),
            ),
        };
        put(buf, inner.x + 1, ry, &text, w.saturating_sub(4), style);
        if let Some(a) = commands[i] {
            app.hits.push((
                Rect::new(inner.x + 1, ry, w.saturating_sub(4), 1),
                Hit::Menu(Some(a)),
            ));
        }
    }
}
