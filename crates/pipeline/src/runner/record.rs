//! History entries and the secrets they must not hold.

use super::*;

pub(super) fn history_entry(
    ctx: &RunCtx,
    template: &Request,
    target: String,
    status: Option<i64>,
    duration_ms: u64,
    size: u64,
    error: Option<String>,
) -> HistoryEntry {
    HistoryEntry {
        ts: history::now_rfc3339(),
        name: ctx.name.clone(),
        path: ctx.path.clone(),
        env: ctx.env.clone(),
        badge: template.badge().to_string(),
        target,
        template: match template {
            Request::Http(h) => h.url.clone(),
            Request::Grpc(g) => format!("{}/{}/{}", g.target, g.service, g.method),
            Request::Ws(w) => w.url.clone(),
            Request::Sse(s) => s.url.clone(),
            Request::Mqtt(m) => m.url.clone(),
            Request::Mcp(m) => format!("{}/{}", m.server, m.target()),
        },
        request: sendito_store::request_file::to_toml(template),
        status,
        duration_ms,
        size,
        error,
        response: None,
    }
}

/// Writes to the debug log a send that stops before it goes out and writes
/// no history (an HTTP pre-request script error or a body that cannot be
/// read).
pub(super) fn log_stopped(ctx: &RunCtx, template: &Request, target: &str, error: &str) {
    let entry = history_entry(ctx, template, target.into(), None, 0, 0, Some(error.into()));
    log_send(&entry);
}

/// Writes the send to the debug log (when it is on), whether or not history
/// is on. The entry holds no secret values, so the log holds none.
fn log_send(entry: &HistoryEntry) {
    let result = match (&entry.error, entry.status) {
        (Some(e), _) => format!("error: {e}"),
        (None, Some(s)) => s.to_string(),
        (None, None) => "done".into(),
    };
    let mut msg = format!(
        "{} {} -> {result} ({} ms, {})",
        entry.badge,
        entry.target,
        entry.duration_ms,
        crate::human_size(entry.size)
    );
    if let Some(p) = &entry.path {
        msg.push_str(&format!(" path={p}"));
    }
    if let Some(e) = &entry.env {
        msg.push_str(&format!(" env={e}"));
    }
    let level = if entry.error.is_some() {
        "ERROR"
    } else {
        "SEND"
    };
    sendito_store::debug_log::log(level, &msg);
}

/// Appends to the history on this thread. Only for the early failure paths
/// that run in closures; [`write_history`] is the normal path.
pub(super) fn append_history(ctx: &RunCtx, template: &Request, entry: &HistoryEntry) {
    log_send(entry);
    if let Some(h) = &ctx.history {
        let _ = history::append(&h.path, entry, h.max_entries);
    }
    record_side(ctx, template, entry);
}

/// Appends to the history off the async workers: the append takes a file lock
/// and may trim the file. `response` becomes the entry's response file.
pub(super) async fn write_history(
    ctx: &RunCtx,
    template: &Request,
    entry: &HistoryEntry,
    response: Option<sendito_store::examples::Example>,
) {
    log_send(entry);
    let h = ctx.history.clone();
    let profile = profile_entry(ctx, template, entry);
    let profile_path = ctx.profile.as_ref().map(|p| p.path.clone());
    let audit = audit_entry(ctx, entry);
    let audit_path = ctx.audit.as_ref().map(|a| a.path.clone());
    if h.is_none() && profile.is_none() && audit.is_none() {
        return;
    }
    let entry = entry.clone();
    let _ = tokio::task::spawn_blocking(move || {
        if let Some(h) = h {
            let _ =
                history::append_with_response(&h.path, &entry, h.max_entries, response.as_ref());
        }
        if let (Some(p), Some(e)) = (profile_path, profile) {
            let _ = sendito_store::profile::append(&p, &e);
        }
        if let (Some(p), Some(e)) = (audit_path, audit) {
            let _ = sendito_store::audit::append(&p, &e);
        }
    })
    .await;
}

/// The profile entry of a normal send, when the response has a status.
fn profile_entry(
    ctx: &RunCtx,
    template: &Request,
    entry: &HistoryEntry,
) -> Option<sendito_store::profile::ProfileEntry> {
    ctx.profile.as_ref()?;
    let status = entry.status?;
    let status = u16::try_from(status).ok();
    Some(sendito_store::profile::ProfileEntry::new(
        sendito_core::fingerprint::request_fingerprint(template, ctx.env.as_deref()),
        ctx.env.clone(),
        status,
        entry.duration_ms,
        entry.size,
    ))
}

/// The audit entry of a send on a production environment.
fn audit_entry(ctx: &RunCtx, entry: &HistoryEntry) -> Option<sendito_store::audit::AuditEntry> {
    let sink = ctx.audit.as_ref()?;
    Some(sendito_store::audit::AuditEntry {
        ts: entry.ts.clone(),
        env: entry.env.clone(),
        source: sink.source.to_string(),
        name: entry.name.clone(),
        path: entry.path.clone(),
        badge: entry.badge.clone(),
        target: entry.target.clone(),
        status: entry.status,
        duration_ms: entry.duration_ms,
        size: entry.size,
        error: entry.error.clone(),
    })
}

/// Writes the profile and audit records synchronously (early paths).
fn record_side(ctx: &RunCtx, template: &Request, entry: &HistoryEntry) {
    if let (Some(p), Some(e)) = (ctx.profile.as_ref(), profile_entry(ctx, template, entry)) {
        let _ = sendito_store::profile::append(&p.path, &e);
    }
    if let (Some(a), Some(e)) = (ctx.audit.as_ref(), audit_entry(ctx, entry)) {
        let _ = sendito_store::audit::append(&a.path, &e);
    }
}

/// Secret values to mask in what the server sends back: every secret variable
/// and, when a Basic password is secret, the encoded credentials.
pub(super) fn http_secrets(req: &HttpRequest, scope: &Scope) -> Vec<String> {
    let mut secrets = scope.secret_values();
    if let sendito_core::Auth::Basic { username, password } = &req.auth {
        let (u, p) = (scope.render(username), scope.render(password));
        if u.secret || p.secret {
            use base64::Engine as _;
            secrets.push(
                base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", u.text, p.text)),
            );
        }
    }
    secrets
}

/// Masks secret values in assertion results; their text reaches the screen
/// and the CLI output, so this runs whatever `mask_echoed_secrets` says.
pub(super) fn scrub_asserts(asserts: &mut [AssertResult], secrets: &[String]) {
    for a in asserts {
        a.actual = sendito_core::vars::scrub(&a.actual, secrets);
        a.label = sendito_core::vars::scrub(&a.label, secrets);
    }
}

/// Masks secret values in an event shown to the user.
pub(super) fn scrub_event(ev: Event, secrets: &[String]) -> Event {
    use sendito_core::vars::scrub;
    let kv = |m: Vec<(String, String)>| -> Vec<(String, String)> {
        m.into_iter()
            .map(|(k, v)| (k, scrub(&v, secrets)))
            .collect()
    };
    match ev {
        Event::Sent { json, at, wall } => Event::Sent {
            json: scrub(&json, secrets),
            at,
            wall,
        },
        Event::Headers { metadata, at } => Event::Headers {
            metadata: kv(metadata),
            at,
        },
        Event::Received {
            json,
            full,
            compact,
            size,
            at,
            wall,
        } => Event::Received {
            json: scrub(&json, secrets),
            full: scrub(&full, secrets),
            compact: scrub(&compact, secrets),
            size,
            at,
            wall,
        },
        Event::Finished {
            code,
            message,
            metadata,
            at,
        } => Event::Finished {
            code,
            message: scrub(&message, secrets),
            metadata: kv(metadata),
            at,
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_failures_are_audited() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".sendito/audit.jsonl");
        let ctx = RunCtx {
            audit: Some(AuditSink {
                path: path.clone(),
                source: "test",
            }),
            ..RunCtx::default()
        };
        let template = Request::new_http();
        let entry = history_entry(
            &ctx,
            &template,
            "https://example.com".into(),
            None,
            0,
            0,
            Some("boom".into()),
        );
        append_history(&ctx, &template, &entry);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"source\":\"test\""), "{text}");
        assert!(text.contains("\"error\":\"boom\""), "{text}");
    }
}
