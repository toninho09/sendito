//! The import and report dialogs.

use super::*;
use crate::keymap::Action;

pub(super) fn draw_import(
    app: &mut App,
    buf: &mut Buffer,
    frame: Frame<'_>,
    is_def: &impl Fn(&str) -> bool,
    i: &mut Import,
    cursor: &mut Option<(u16, u16)>,
) {
    let (_, inner) = shell(app, buf, frame.body, 100, 17, "Import", frame.theme);
    let tw = inner.width.saturating_sub(4);
    let key = app.dialog_key(Action::DialogConfirm);
    // The button names two keys: a terminal with flow control takes Ctrl+S.
    let import = app
        .keymap
        .keys_in(crate::keymap::Ctx::Dialog, Action::DialogConfirm, app.vim)
        .into_iter()
        .take(2)
        .collect::<Vec<_>>()
        .join(" / ");
    let note = frame.theme.dialog_dim();
    put(
        buf,
        inner.x + 2,
        inner.y + 1,
        "Paste curl or a collection, or type a path: Postman, Insomnia, OpenAPI, .http or Bruno.",
        tw,
        note,
    );
    put(
        buf,
        inner.x + 2,
        inner.y + 2,
        &format!(
            "Paths start where you started Sendito, then the collection. Tab completes; {key} imports."
        ),
        tw,
        note,
    );
    // What the text would import, checked when it changes.
    let text = i.input.text();
    if text != i.previewed {
        i.preview = app.import_preview(&text);
        i.previewed = text;
    }
    if let Some((line, bad)) = &i.preview {
        let st = frame.theme.on_overlay(if *bad {
            frame.theme.err
        } else {
            frame.theme.ok
        });
        put(
            buf,
            inner.x + 2,
            inner.y + 3,
            &truncate(line, tw as usize),
            tw,
            st,
        );
    }
    let er = Rect::new(inner.x + 2, inner.y + 5, tw, inner.height.saturating_sub(8));
    let tr = input_box(buf, er, true, frame.theme);
    *cursor = i.input.render(tr, buf, frame.theme, true, is_def);
    app.hits.push((tr, Hit::Overlay(OverlayHit::Input)));
    if let Some(e) = &i.error {
        put(
            buf,
            inner.x + 2,
            inner.y + inner.height.saturating_sub(2),
            &truncate(e, tw as usize),
            tw,
            frame.theme.on_overlay(frame.theme.err),
        );
    }
    buttons(
        app,
        buf,
        inset(inner, 2, 0),
        &[&format!("Import ({import})"), "Cancel (Esc)"],
        None,
        &|i| OverlayHit::Button(i),
        frame.theme,
    );
}

pub(super) fn draw_report(app: &mut App, buf: &mut Buffer, frame: Frame<'_>, rep: &mut Report) {
    let w = frame.area.width.min(100).saturating_sub(8).max(10) as usize;
    // Rows as the wrapped viewer draws them (it breaks long words too).
    let mode = rep.viewer.mode;
    let lines: usize = (0..rep.viewer.doc.line_count(mode))
        .map(|i| {
            let mut rows = 1;
            sendito_pipeline::doc::wrap_breaks(&rep.viewer.doc.line_ref(mode, i), w, |_| rows += 1);
            rows
        })
        .sum();
    let lines = lines.min(u16::MAX as usize) as u16;
    let (r, inner) = shell(
        app,
        buf,
        frame.body,
        100,
        (lines.saturating_add(6))
            .min(frame.area.height.saturating_sub(2))
            .max(4),
        &rep.title,
        frame.theme,
    );
    // Padding around the text; a blank row separates it from the buttons.
    let vr = Rect::new(
        inner.x + 2,
        inner.y + 1,
        inner.width.saturating_sub(4),
        inner.height.saturating_sub(3),
    );
    rep.viewer.wrap = true;
    rep.viewer.render(vr, buf, frame.theme, false);
    set_bg_unset(buf, vr, frame.theme);
    // The text area starts (or drags) a selection, like the response pane.
    app.hits.push((vr, Hit::Overlay(OverlayHit::ReportView)));
    scrollbar(
        buf,
        r,
        rep.viewer.scroll,
        rep.viewer.row_count(),
        vr.height as usize,
        true,
        frame.theme,
    );
    let by = inner.y + inner.height.saturating_sub(1);
    let copy = if rep.copied {
        "Copy again (y)"
    } else {
        "Copy (y)"
    };
    let bar = inset(inner, 2, 0);
    let x1 = button(buf, bar.x, by, copy, false, frame.theme);
    app.hits.push((
        Rect::new(bar.x, by, x1 - bar.x, 1),
        Hit::Overlay(OverlayHit::Button(0)),
    ));
    let x2 = button(buf, x1 + 2, by, "Close (Esc)", false, frame.theme);
    // Where the view is, so a long report reads as scrollable.
    if rep.viewer.row_count() > vr.height as usize {
        let pos = format!("{} · ↑↓ PgUp PgDn scroll", rep.viewer.status());
        let pw = pos.width() as u16;
        if x2 + pw + 2 < inner.x + inner.width {
            put(
                buf,
                inner.x + inner.width - pw - 2,
                by,
                &pos,
                pw,
                frame.theme.dialog_dim(),
            );
        }
    }
    app.hits.push((
        Rect::new(x1 + 2, by, x2 - x1 - 2, 1),
        Hit::Overlay(OverlayHit::Button(1)),
    ));
}

/// The Problems overlay: one row per local diagnostic.
pub(super) fn draw_problems(
    app: &mut App,
    buf: &mut Buffer,
    frame: Frame<'_>,
    p: &mut ProblemsView,
) {
    let theme = frame.theme;
    let h = (p.items.len() as u16 + 5)
        .min(frame.area.height.saturating_sub(3))
        .max(5);
    let (_, inner) = shell(app, buf, frame.body, 100, h, "Problems", theme);
    let rows = inner.height.saturating_sub(4) as usize;
    if rows == 0 {
        return;
    }
    let start = p.sel.saturating_sub(rows.saturating_sub(1));
    for (i, d) in p.items.iter().enumerate().skip(start).take(rows) {
        let y = inner.y + 1 + (i - start) as u16;
        let selected = i == p.sel;
        let tag = if d.severity == crate::diagnostics::Severity::Error {
            "✗"
        } else {
            "⚠"
        };
        let where_ = if d.field.is_some() {
            format!("{} {}:{}", d.label(), d.line + 1, d.col + 1)
        } else {
            d.label()
        };
        let text = format!("{tag} {where_} · {}", d.message);
        let style = if selected {
            theme.bold(theme.fg(theme.accent))
        } else if d.severity == crate::diagnostics::Severity::Error {
            theme.on_overlay(theme.err)
        } else {
            frame.text
        };
        put(
            buf,
            inner.x + 2,
            y,
            &truncate(&text, inner.width.saturating_sub(4) as usize),
            inner.width.saturating_sub(4),
            style,
        );
    }
    let by = inner.y + inner.height.saturating_sub(1);
    put(
        buf,
        inner.x + 2,
        by,
        "↑↓ move · Enter jump · Esc close",
        inner.width.saturating_sub(4),
        theme.dialog_dim(),
    );
}

pub(super) fn draw_watch_options(
    app: &mut App,
    buf: &mut Buffer,
    frame: Frame<'_>,
    is_def: &impl Fn(&str) -> bool,
    v: &mut WatchOptionsView,
    cursor: &mut Option<(u16, u16)>,
) {
    let theme = frame.theme;
    let (_, inner) = shell(app, buf, frame.body, 78, 14, "Watch options", theme);
    let label_w = 16u16;
    let mut y = inner.y + 1;
    let row = |buf: &mut Buffer, y: u16, label: &str, value: &str, sel: bool| {
        put(
            buf,
            inner.x + 2,
            y,
            label,
            label_w,
            if sel {
                theme.bold(theme.fg(theme.accent))
            } else {
                theme.dialog_dim()
            },
        );
        put(
            buf,
            inner.x + 2 + label_w,
            y,
            value,
            inner.width.saturating_sub(label_w + 4),
            if sel {
                theme.bold(theme.fg(theme.accent))
            } else {
                frame.text
            },
        );
    };
    let on = |b: bool| if b { "‹ On ›" } else { "‹ Off ›" };
    row(
        buf,
        y,
        "Interval",
        &format!("‹ {}s ›", WATCH_INTERVALS[v.interval_idx]),
        v.focus == 0,
    );
    y += 2;
    row(buf, y, "Stop on error", on(v.stop_on_error), v.focus == 1);
    y += 1;
    row(
        buf,
        y,
        "Stop if status changes",
        on(v.stop_on_status_change),
        v.focus == 2,
    );
    y += 1;
    row(
        buf,
        y,
        "Stop if body changes",
        on(v.stop_on_body_change),
        v.focus == 3,
    );
    y += 2;
    for (focus, label, ed) in [
        (4usize, "When", &mut v.when),
        (5usize, "When jq", &mut v.when_jq),
    ] {
        put(
            buf,
            inner.x + 2,
            y,
            label,
            label_w,
            if v.focus == focus {
                theme.bold(theme.fg(theme.accent))
            } else {
                theme.dialog_dim()
            },
        );
        let er = input_box(
            buf,
            Rect::new(
                inner.x + 2 + label_w,
                y,
                inner.width.saturating_sub(label_w + 4),
                1,
            ),
            v.focus == focus,
            theme,
        );
        let c = ed.render(er, buf, theme, v.focus == focus, is_def);
        if v.focus == focus {
            *cursor = c;
        }
        y += 2;
    }
    if let Some(e) = &v.error {
        put(
            buf,
            inner.x + 2,
            inner.y + inner.height.saturating_sub(2),
            &truncate(e, inner.width.saturating_sub(4) as usize),
            inner.width.saturating_sub(4),
            theme.on_overlay(theme.err),
        );
    }
    put(
        buf,
        inner.x + 2,
        inner.y + inner.height.saturating_sub(1),
        "Enter starts the watch · ↑↓ Tab move · ←→ Space change · Esc cancels",
        inner.width.saturating_sub(4),
        theme.dialog_dim(),
    );
}
