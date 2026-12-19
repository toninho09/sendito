//! Opens a WebSocket session: the request's messages, or one GraphQL
//! subscription (`graphql_ws`).

use super::graphql_ws::{GraphqlWs, Step};
use super::*;

/// Commands from the UI to a running WebSocket session.
#[derive(Debug, Clone)]
pub enum WsControl {
    /// One text frame.
    Text(String),
    /// One binary frame (raw bytes).
    Binary(Vec<u8>),
    /// Start the close handshake (1000).
    EndStream,
    /// Abort without a close handshake.
    Cancel,
}

/// Progress of a WebSocket session, forwarded to the UI as it happens.
#[derive(Debug, Clone)]
pub enum WsUpdate {
    Started {
        resolved: Box<sendito_core::resolve::ResolvedWs>,
    },
    Event(sendito_ws::Event),
    Error(String),
    Done {
        scripts: ScriptResults,
        scope_errors: Vec<String>,
        /// The configuration problem behind the error.
        hint: Option<diagnose::Hint>,
    },
}

pub(super) fn scrub_ws_event(ev: sendito_ws::Event, secrets: &[String]) -> sendito_ws::Event {
    use sendito_core::vars::scrub;
    let kv = |m: Vec<(String, String)>| -> Vec<(String, String)> {
        m.into_iter()
            .map(|(k, v)| (k, scrub(&v, secrets)))
            .collect()
    };
    match ev {
        sendito_ws::Event::Handshake {
            status,
            headers,
            subprotocol,
            at,
            wall,
        } => sendito_ws::Event::Handshake {
            status,
            // Set-Cookie values are masked, as on an HTTP response.
            headers: kv(headers)
                .into_iter()
                .map(|(k, v)| {
                    if k.eq_ignore_ascii_case("set-cookie") {
                        (k, "••••••".to_string())
                    } else {
                        (k, v)
                    }
                })
                .collect(),
            subprotocol,
            at,
            wall,
        },
        sendito_ws::Event::Sent {
            kind,
            preview,
            size,
            at,
            wall,
        } => sendito_ws::Event::Sent {
            kind,
            preview: scrub(&preview, secrets),
            size,
            at,
            wall,
        },
        sendito_ws::Event::Received {
            kind,
            preview,
            size,
            at,
            wall,
        } => sendito_ws::Event::Received {
            kind,
            preview: scrub(&preview, secrets),
            size,
            at,
            wall,
        },
        sendito_ws::Event::Finished { code, reason, at } => sendito_ws::Event::Finished {
            code,
            reason: scrub(&reason, secrets),
            at,
        },
    }
}

/// The close code the session must end with to count as a success.
pub(super) const WS_CLEAN_CLOSE: u16 = 1000;

/// The HTTP equivalent of a resolved WebSocket URL: the cookie jar only speaks
/// HTTP, and `ws`/`wss` mean the same origin and secure flag as `http`/`https`.
pub(super) fn http_equivalent(url: &str) -> String {
    match url.strip_prefix("wss://") {
        Some(rest) => format!("https://{rest}"),
        None => match url.strip_prefix("ws://") {
            Some(rest) => format!("http://{rest}"),
            None => url.to_string(),
        },
    }
}

/// The HTTP request that asks for the GraphQL schema of a GraphQL
/// WebSocket request: a POST to the HTTP equivalent of its URL with its
/// headers and auth.
pub fn ws_graphql_http(w: &WebSocketRequest, scope: &Scope) -> HttpRequest {
    // The URL without the API key query: the HTTP auth adds it again.
    let plain = WebSocketRequest {
        auth: Auth::None,
        ..w.clone()
    };
    let url = http_equivalent(&sendito_core::resolve::resolve_ws(&plain, scope).url);
    let g = w.graphql.clone().unwrap_or_default();
    HttpRequest {
        method: "POST".into(),
        url,
        headers: w.headers.clone(),
        auth: w.auth.clone(),
        body: Body::GraphQL {
            query: g.query,
            variables: g.variables,
            operation_name: g.operation_name,
        },
        ..Default::default()
    }
}

/// Runs a WebSocket session. Updates go to `updates`; `control` drives
/// interactive input (like the gRPC streaming path).
pub async fn exec_ws(
    ctx: &RunCtx,
    req: &WebSocketRequest,
    mut scope: Scope,
    scope_errors: Vec<String>,
    updates: mpsc::UnboundedSender<WsUpdate>,
    mut control: mpsc::UnboundedReceiver<Control>,
) {
    let PrePhase {
        req,
        mut results,
        error: pre_error,
    } = prepare(ctx, req, &mut scope).await;
    let req = &req;
    let mut resolved = sendito_core::resolve::resolve_ws(req, &scope);
    // `timeout_ms` unset falls back to `[websocket] timeout_ms`; 0 means no
    // limit in either place.
    if resolved.timeout_ms.is_none() {
        resolved.timeout_ms = Some(ctx.ws_timeout_ms);
    }
    if resolved.timeout_ms == Some(0) {
        resolved.timeout_ms = None;
    }
    let cx = diagnose::Context {
        timeout_ms: resolved.timeout_ms,
        verify_tls: Some(resolved.verify_tls),
        timeout_key: "[websocket] timeout_ms",
        ..diagnose::Context::of(ctx)
    };
    let template = Request::Ws(req.clone());
    let target = match mask_request(&template, &scope) {
        Request::Ws(w) => sendito_core::resolve::resolve_ws(&w, &Scope::new()).url,
        _ => String::new(),
    };
    let started = std::time::Instant::now();
    let fail_secrets = scope.secret_values();
    let fail = |msg: String, results: ScriptResults| {
        let msg = sendito_core::vars::scrub(&msg, &fail_secrets);
        let entry = history_entry(
            ctx,
            &template,
            target.clone(),
            None,
            started.elapsed().as_millis() as u64,
            0,
            Some(msg.clone()),
        );
        append_history(ctx, &template, &entry);
        let _ = updates.send(WsUpdate::Error(msg.clone()));
        let _ = updates.send(WsUpdate::Done {
            scripts: results,
            scope_errors: scope_errors.clone(),
            hint: diagnose::transport(&msg, &cx),
        });
    };
    if let Some(e) = pre_error {
        return fail(e, results);
    }
    if req.auth.kind().http_only() {
        return fail(
            format!(
                "{} authentication is only supported for HTTP requests",
                req.auth.kind().label()
            ),
            results,
        );
    }
    // A JWT is signed now; the token is masked like the other secrets.
    match jwt_token(&ctx.root, ctx.confine_files, resolved.signed.as_ref()).await {
        Ok(Some(token)) => {
            scope.set(SIGNED_LAYER, "jwt", VarValue::secret(token.clone()));
            resolved
                .headers
                .push(("Authorization".into(), format!("Bearer {token}")));
        }
        Ok(None) => {}
        Err(e) => return fail(e, results),
    }
    if resolved.url.is_empty() {
        return fail("choose a WebSocket URL first".into(), results);
    }
    let proxy = match sendito_ws::WsProxy::of(ctx.send.proxy.as_ref()) {
        Ok(p) => p,
        Err(e) => return fail(e, results),
    };
    // A GraphQL session offers its protocol first, then the request's
    // subprotocols, and sends `connection_init` instead of the messages.
    let mut subprotocols = resolved.subprotocols.clone();
    let mut graphql = None;
    if let Some(g) = &resolved.graphql {
        match GraphqlWs::new(g) {
            Ok(state) => graphql = Some(state),
            Err(e) => return fail(e, results),
        }
        let name = g.protocol.as_str().to_string();
        subprotocols.retain(|p| *p != name);
        subprotocols.insert(0, name);
    }
    let mut settings = sendito_ws::ConnSettings {
        url: resolved.url.clone(),
        headers: resolved.headers.clone(),
        subprotocols,
        verify_tls: resolved.verify_tls,
        handshake_timeout: resolved.timeout_ms.map(Duration::from_millis),
        deadline: resolved.deadline_ms.map(Duration::from_millis),
        close_timeout: sendito_ws::CLOSE_TIMEOUT,
        tls: ctx.send.tls.clone(),
        proxy,
    };
    // The collection cookie jar can add a Cookie header to the handshake. The
    // jar speaks HTTP, so a ws:// URL is presented to it as http:// (and wss as
    // https): the same host, path and secure flag the cookie rules depend on.
    let cookie_url = http_equivalent(&resolved.url);
    let cookies_on = req.options.cookies.unwrap_or(ctx.cookie_jar);
    let jar_env = ctx.env.as_deref().unwrap_or(COLLECTION_ENV);
    let mut cookie_secrets = Vec::new();
    if cookies_on {
        match jar_request(&ctx.root, jar_env, &cookie_url).await {
            Ok((header, secrets)) => {
                cookie_secrets = secrets;
                if let Some(header) = header {
                    settings.headers.push(("Cookie".into(), header));
                }
            }
            Err(e) => return fail(e, results),
        }
    }
    let mut session = match sendito_ws::open(&settings).await {
        Ok(s) => s,
        Err(e) => return fail(e.to_string(), results),
    };
    // The opening messages go out right after the handshake, in order.
    let frames = match (&graphql, sendito_ws::parse_messages(&resolved.messages)) {
        (Some((_, init)), _) => vec![sendito_ws::Frame::Text(init.clone())],
        (None, Ok(f)) => f,
        (None, Err(e)) => {
            session.cancel();
            return fail(e, results);
        }
    };
    let mut graphql = graphql.map(|(state, _)| state);
    // The server must answer `connection_init` within the handshake timeout.
    let ack_deadline = resolved
        .timeout_ms
        .filter(|_| graphql.is_some())
        .map(|ms| tokio::time::Instant::now() + Duration::from_millis(ms));
    let mut graphql_error = None;
    let mut initial_error = None;
    for f in frames {
        let r = match f {
            sendito_ws::Frame::Text(t) => session.send_text(t),
            sendito_ws::Frame::Binary(b) => session.send_binary(b),
        };
        if let Err(e) = r {
            initial_error = Some(e.to_string());
            break;
        }
    }
    let secrets = scope.secret_values();
    // The UI shows this URL ("connecting to"): a key in the query is masked.
    let mut shown = resolved.clone();
    shown.url = sendito_core::vars::scrub(&shown.url, &secrets);
    let _ = updates.send(WsUpdate::Started {
        resolved: Box::new(shown),
    });
    let mut summary = WsSummary::new();
    let mut control_open = true;
    if let Some(e) = initial_error {
        let _ = updates.send(WsUpdate::Error(e.clone()));
    }
    loop {
        tokio::select! {
            ev = session.events.recv() => {
                let Some(ev) = ev else { break };
                if cookies_on
                    && let sendito_ws::Event::Handshake { headers, .. } = &ev
                {
                    // Store cookies the handshake response set.
                    let sets = set_cookie_headers(headers);
                    if !sets.is_empty()
                        && let Err(e) = jar_store(&ctx.root, jar_env, &cookie_url, &sets).await
                    {
                        let _ = updates.send(WsUpdate::Error(format!(
                            "cookies not stored: {e}"
                        )));
                    }
                }
                let done = matches!(ev, sendito_ws::Event::Finished { .. });
                summary.add(&ev);
                if let (Some(g), sendito_ws::Event::Received { kind: sendito_ws::FrameKind::Text, preview, .. }) =
                    (graphql.as_mut(), &ev)
                {
                    for step in g.on_text(preview) {
                        match step {
                            Step::Send(text) => {
                                if let Err(e) = session.send_text(text) {
                                    let _ = updates.send(WsUpdate::Error(e.to_string()));
                                }
                            }
                            Step::Close => session.close(),
                            Step::Error(e) => {
                                let e = sendito_core::vars::scrub(&e, &secrets);
                                let _ = updates.send(WsUpdate::Error(e.clone()));
                                graphql_error = Some(e);
                            }
                        }
                    }
                }
                let ev = if ctx.mask_echoed_secrets { scrub_ws_event(ev, &secrets) } else { ev };
                let _ = updates.send(WsUpdate::Event(ev));
                if done { break; }
            }
            cmd = control.recv(), if control_open => {
                let cmd = cmd.and_then(|c| match c {
                    Control::Ws(w) => Some(w),
                    Control::Grpc(_) | Control::Sse(_) | Control::Mqtt(_) => None,
                });
                match cmd {
                    Some(WsControl::Text(text)) => {
                        let rendered = scope.render(&text).text;
                        if let Err(e) = session.send_text(rendered) {
                            let _ = updates.send(WsUpdate::Error(e.to_string()));
                        }
                    }
                    Some(WsControl::Binary(bytes)) => {
                        if let Err(e) = session.send_binary(bytes) {
                            let _ = updates.send(WsUpdate::Error(e.to_string()));
                        }
                    }
                    // A GraphQL subscription ends with `complete` (legacy:
                    // `stop`), then the close handshake.
                    Some(WsControl::EndStream | WsControl::Cancel) if graphql.is_some() => {
                        if let Some(stop) = graphql.as_ref().and_then(GraphqlWs::stop_frame) {
                            let _ = session.send_text(stop);
                        }
                        session.close();
                    }
                    Some(WsControl::EndStream) => session.close(),
                    Some(WsControl::Cancel) => session.cancel(),
                    // The controller went away (headless runs). With a deadline
                    // the session runs until it expires, so a scripted run sees
                    // every frame the server sends; without one there is nothing
                    // to wait for, and the close handshake ends it. `close()`
                    // is also bounded by `close_timeout`, so this never hangs.
                    // A GraphQL subscription runs until the server completes it.
                    None => {
                        control_open = false;
                        if resolved.deadline_ms.is_none() && graphql.is_none() {
                            session.close();
                        }
                    }
                }
            }
            _ = super::sse::wait_deadline(ack_deadline), if graphql.as_ref().is_some_and(|g| !g.acked()) => {
                let e = format!(
                    "the server sent no connection_ack within {} ms",
                    resolved.timeout_ms.unwrap_or_default()
                );
                let _ = updates.send(WsUpdate::Error(e.clone()));
                graphql_error = Some(e);
                // Once: the session closes now.
                graphql = None;
                session.close();
            }
        }
    }
    // Scripts see the handshake headers, the close code as status and the
    // last text frame as body.
    let WsSummary {
        code,
        reason,
        headers,
        mut body,
        total_ms,
        size,
    } = summary;
    // The scripts of a GraphQL session read the last `next` payload.
    if let Some(payload) = graphql.and_then(|g| g.payload) {
        body = payload;
    }
    // Cookie values the handshake set are secret, as on an HTTP response.
    cookie_secrets.extend(sendito_store::cookies::response_secrets(
        &set_cookie_headers(&headers),
    ));
    let total = total_ms.unwrap_or_else(|| started.elapsed().as_millis() as u64);
    let view = ResponseView {
        status: code,
        headers: &headers,
        body: &body,
        timing: &[("total", Duration::from_millis(total))],
    };
    response_phase(&req.common.scripts, &view, &mut scope, &mut results, &[]);
    scrub_asserts(
        &mut results.asserts,
        &[&secrets[..], &cookie_secrets[..]].concat(),
    );
    let err = if let Some(e) = graphql_error {
        Some(e)
    } else if code == WS_CLEAN_CLOSE {
        None
    } else if reason.is_empty() {
        Some(format!("close {code}"))
    } else {
        // The peer's reason can echo a secret: mask it before history.
        let all = [&secrets[..], &cookie_secrets[..]].concat();
        Some(format!(
            "close {code}: {}",
            sendito_core::vars::scrub(&reason, &all)
        ))
    };
    let entry = history_entry(ctx, &template, target, Some(code as i64), total, size, err);
    write_history(ctx, &template, &entry, None).await;
    let _ = updates.send(WsUpdate::Done {
        scripts: results,
        scope_errors,
        hint: None,
    });
}

/// What scripts and history need from a WebSocket session, kept as events
/// arrive: the close code and reason, the handshake headers, the last text
/// frame, the total time and the received bytes.
pub(super) struct WsSummary {
    code: u16,
    reason: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    total_ms: Option<u64>,
    size: u64,
}

impl WsSummary {
    fn new() -> Self {
        Self {
            code: 1006,
            reason: String::new(),
            headers: Vec::new(),
            body: Vec::new(),
            total_ms: None,
            size: 0,
        }
    }

    fn add(&mut self, e: &sendito_ws::Event) {
        match e {
            sendito_ws::Event::Handshake { headers, .. } => self.headers = headers.clone(),
            sendito_ws::Event::Received {
                kind,
                preview,
                size,
                ..
            } => {
                if *kind == sendito_ws::FrameKind::Text {
                    self.body = preview.as_bytes().to_vec();
                }
                self.size += *size as u64;
            }
            sendito_ws::Event::Finished {
                code, reason, at, ..
            } => {
                self.code = *code;
                self.reason = reason.clone();
                self.total_ms = Some(at.as_millis() as u64);
            }
            _ => {}
        }
    }
}
