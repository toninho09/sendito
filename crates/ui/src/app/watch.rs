//! TUI watch options and stop conditions.

use super::*;
use crate::overlay::{WATCH_INTERVALS, WatchOptionsView};

impl App {
    pub(super) fn open_watch_options(&mut self) {
        let Some(t) = self.tab() else {
            return;
        };
        if t.ed.kind != Kind::Http || t.folder.is_some() || t.run.is_some() {
            return self.set_status(
                "watch repeats HTTP requests; open an HTTP request first",
                StatusKind::Warn,
            );
        }
        let (secs, opts) = match &t.watch {
            Some(w) => (w.interval.as_secs(), w.options.clone()),
            None => (
                self.project.config.ui.watch_interval_s.max(1),
                crate::tab::WatchOptions::default(),
            ),
        };
        self.overlay = Some(Overlay::WatchOptions(WatchOptionsView::new(secs, &opts)));
    }

    pub(super) fn watch_options_key(&mut self, v: &mut WatchOptionsView, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc => false,
            KeyCode::Enter => {
                let opts = self.watch_view_options(v);
                let secs = WATCH_INTERVALS[v.interval_idx];
                if let Err(e) = validate_watch_options(&opts) {
                    v.error = Some(e);
                    return true;
                }
                let prod_needs = self.tab().is_some_and(|t| {
                    self.active_env_production
                        && sendito_core::fingerprint::needs_production_confirmation(&t.model)
                });
                if prod_needs {
                    let env = self.active_env.clone().unwrap_or_default();
                    let badge = self.tab().map(|t| t.badge()).unwrap_or_default();
                    self.overlay = Some(Overlay::Confirm(Confirm::new(
                        "Production environment",
                        format!(
                            "Watch {badge} in environment \"{env}\" marked production? Each repeat will send it."
                        ),
                        vec!["Start watch".into(), "Cancel".into()],
                        ConfirmAction::StartWatch {
                            seconds: secs,
                            options: opts,
                        },
                    )));
                    return false;
                }
                self.start_watch(secs, opts, false);
                false
            }
            KeyCode::Up | KeyCode::BackTab => {
                v.focus = (v.focus + 5) % 6;
                true
            }
            KeyCode::Down | KeyCode::Tab => {
                v.focus = (v.focus + 1) % 6;
                true
            }
            KeyCode::Left | KeyCode::Right if v.focus <= 3 => {
                let dir = if key.code == KeyCode::Left { -1 } else { 1 };
                match v.focus {
                    0 => {
                        v.interval_idx =
                            crate::list::cycle(v.interval_idx, dir, WATCH_INTERVALS.len())
                    }
                    1 => v.stop_on_error = !v.stop_on_error,
                    2 => v.stop_on_status_change = !v.stop_on_status_change,
                    _ => v.stop_on_body_change = !v.stop_on_body_change,
                }
                v.error = None;
                true
            }
            KeyCode::Char(' ') if v.focus <= 3 => {
                match v.focus {
                    1 => v.stop_on_error = !v.stop_on_error,
                    2 => v.stop_on_status_change = !v.stop_on_status_change,
                    3 => v.stop_on_body_change = !v.stop_on_body_change,
                    _ => {}
                }
                true
            }
            _ if v.focus == 4 || v.focus == 5 => {
                let ed = if v.focus == 4 {
                    &mut v.when
                } else {
                    &mut v.when_jq
                };
                ed.handle_key(&key, false, &mut self.clipboard);
                v.error = None;
                true
            }
            _ => true,
        }
    }

    fn watch_view_options(&self, v: &WatchOptionsView) -> crate::tab::WatchOptions {
        crate::tab::WatchOptions {
            stop_on_error: v.stop_on_error,
            stop_on_status_change: v.stop_on_status_change,
            stop_on_body_change: v.stop_on_body_change,
            when: v.when.text().trim().to_string(),
            when_jq: v.when_jq.text().trim().to_string(),
        }
    }
}

fn validate_watch_options(o: &crate::tab::WatchOptions) -> Result<(), String> {
    if !o.when.is_empty() {
        sendito_core::condition::parse_when(&o.when)?;
    }
    if !o.when_jq.is_empty() {
        sendito_core::jq::check(&o.when_jq)?;
    }
    Ok(())
}

/// Why a watched response should stop the watch, if it should.
pub(super) fn watch_stop_reason(
    options: Option<&crate::tab::WatchOptions>,
    old: Option<&Response>,
    new: &Response,
    outcome: &HttpOutcome,
    raw_body: &[u8],
) -> Option<String> {
    let options = options?;
    if options.stop_on_error && (outcome.response.is_err() || outcome.scripts.failed_asserts() > 0)
    {
        return Some("watch stopped: request failed".into());
    }
    let previous = old.filter(|o| !o.summary.status.is_empty());
    let status_changed = previous.is_some_and(|o| {
        o.summary.code != new.summary.code || o.summary.status != new.summary.status
    });
    let body_changed = previous.is_some_and(|o| o.body_bytes() != new.body.doc.bytes());
    if options.stop_on_status_change && status_changed {
        return Some("watch stopped: status changed".into());
    }
    if options.stop_on_body_change && body_changed {
        return Some("watch stopped: body changed".into());
    }
    let Ok(resp) = &outcome.response else {
        return None;
    };
    let body = raw_body;
    let timing: Vec<(&str, std::time::Duration)> = vec![
        ("total", resp.timing.total),
        ("ttfb", resp.timing.ttfb),
        ("download", resp.timing.download),
    ];
    let view = sendito_core::script::ResponseView {
        status: resp.status,
        headers: &resp.headers,
        body,
        timing: &timing,
    };
    if !options.when.is_empty() {
        match sendito_core::condition::parse_when(&options.when) {
            Ok(cond) => match cond.matches(&view, status_changed || body_changed) {
                Ok(true) => return Some("watch stopped: condition matched".into()),
                Ok(false) => {}
                Err(e) => return Some(format!("watch stopped: condition: {e}")),
            },
            Err(e) => return Some(format!("watch stopped: condition: {e}")),
        }
    }
    if !options.when_jq.is_empty() {
        match sendito_core::jq::eval_bool(&options.when_jq, body) {
            Ok(true) => return Some("watch stopped: jq condition matched".into()),
            Ok(false) => {}
            Err(e) => return Some(format!("watch stopped: jq: {e}")),
        }
    }
    None
}
