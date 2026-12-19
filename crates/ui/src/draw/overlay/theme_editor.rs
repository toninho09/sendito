use super::*;
use crate::keymap::Action;
use crate::overlay::theme_editor::ThemeEditor;
use crate::theme::{TOKENS, color_toml};

pub(super) fn draw_theme_editor(
    app: &mut App,
    buf: &mut Buffer,
    frame: Frame<'_>,
    e: &mut ThemeEditor,
    cursor: &mut Option<(u16, u16)>,
) {
    let theme = frame.theme;
    let (_, inner) = shell(app, buf, frame.body, 74, 22, "Theme editor", theme);
    if inner.height < 5 || inner.width < 20 {
        return;
    }
    let x = inner.x;
    let y = inner.y;
    put(buf, x, y, "Name", 6, frame.text);
    let name = Rect::new(x + 6, y, inner.width - 6, 1);
    let area = input_box(buf, name, e.editing_name, theme);
    *cursor = e.name.render(area, buf, theme, e.editing_name, &|_| true);
    app.hits.push((area, Hit::Overlay(OverlayHit::ThemeName)));
    let h = (inner.height - 4) as usize;
    let start = e
        .sel
        .saturating_sub(h / 2)
        .min(TOKENS.len().saturating_sub(h));
    let col = (inner.width / 2).min(25);
    for (i, (token, doc)) in TOKENS.iter().enumerate().skip(start).take(h) {
        let ry = y + 1 + (i - start) as u16;
        let row = Rect::new(x, ry, inner.width, 1);
        let color = e.base.color(token).unwrap_or_default();
        let style = if i == e.sel {
            theme.selected()
        } else {
            frame.text
        };
        put(buf, x, ry, token, col - 1, style);
        let value_w = (inner.width - col - 2).min(15);
        let value = Rect::new(x + col, ry, value_w, 1);
        if i == e.sel && !e.editing_name {
            let area = input_box(buf, value, true, theme);
            *cursor = e.color.render(area, buf, theme, true, &|_| true);
        } else {
            put(
                buf,
                value.x,
                ry,
                color_toml(color).trim_matches('"'),
                value_w,
                style,
            );
        }
        let sx = value.right();
        let swatch = if theme.mono { style } else { style.fg(color) };
        put(buf, sx, ry, "██", 2, swatch);
        put(
            buf,
            sx + 2,
            ry,
            doc.trim(),
            inner.right() - sx - 2,
            theme.dialog_dim(),
        );
        app.hits
            .push((row, Hit::Overlay(OverlayHit::ThemeColor(i))));
    }
    let warning = e.problems.first().map(|s| {
        let more = e.problems.len() - 1;
        if more == 0 {
            s.clone()
        } else {
            format!("{s} · {more} more contrast warnings")
        }
    });
    if let Some(s) = warning {
        put(
            buf,
            x,
            inner.bottom() - 3,
            &s,
            inner.width,
            theme.on_overlay(theme.warn),
        );
    }
    if let Some(err) = &e.error {
        put(
            buf,
            x,
            inner.bottom() - 2,
            err,
            inner.width,
            theme.on_overlay(theme.err),
        );
    }
    let save = format!("Save ({})", app.dialog_key(Action::DialogConfirm));
    buttons(
        app,
        buf,
        inner,
        &[&save, "Cancel"],
        None,
        &OverlayHit::Button,
        theme,
    );
}
