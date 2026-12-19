//! `sendito watch`: repeat one HTTP request and test a condition.

use std::io::Write;
use std::time::Duration;

use sendito_core::condition::parse_when;
use sendito_core::script::ResponseView;
use sendito_pipeline::suite;

use crate::*;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn watch_cmd(
    request: &Path,
    env: Option<String>,
    interval: Option<u64>,
    when: Option<String>,
    when_jq: Option<String>,
    exec: Option<String>,
    exit_on_match: bool,
    allow_production: bool,
    allow_unresolved: bool,
    prompts: Vec<(String, String)>,
) -> ExitCode {
    if when.is_none() && when_jq.is_none() {
        fail!("watch needs a condition: --when EXPR or --when-jq EXPR");
        return ExitCode::from(3);
    }
    let condition = match when.as_deref() {
        Some(text) => match parse_when(text) {
            Ok(c) => Some(c),
            Err(e) => {
                fail!("--when: {e}");
                return ExitCode::from(3);
            }
        },
        None => None,
    };
    if let Some(expr) = when_jq.as_deref()
        && let Err(e) = sendito_core::jq::check(expr)
    {
        fail!("--when-jq: {e}");
        return ExitCode::from(3);
    }
    let (project, rel, req) = match load(request, &env) {
        Ok(v) => v,
        Err((e, code)) => {
            fail!("{e}");
            return ExitCode::from(code);
        }
    };
    let Request::Http(_) = &req else {
        fail!(
            "sendito watch sends HTTP requests only, not {}",
            req.badge()
        );
        return ExitCode::from(3);
    };
    let production = env_production(&project, &env);
    if production
        && !allow_production
        && sendito_core::fingerprint::needs_production_confirmation(&req)
    {
        fail!(
            "{}: {} mutates environment \"{}\" marked production; pass --allow-production",
            rel,
            req.badge(),
            env.as_deref().unwrap_or("")
        );
        return ExitCode::from(3);
    }
    let interval_s = interval
        .unwrap_or(project.config.ui.watch_interval_s)
        .max(1);
    let (mut scope, errors, failed) = scope_of(&project, &env).await;
    for e in &errors {
        warn!("{e}");
    }
    let req = match suite::in_folders(&project, &rel, &req, &mut scope) {
        Ok((r, note)) => {
            if let Some(note) = note {
                eprintln!("note: {note}");
            }
            r
        }
        Err(e) => {
            fail!("{e}");
            return ExitCode::from(3);
        }
    };
    let mut answers = super::ask::Answers::new();
    let ask = |req: &Request, scope: &Scope| {
        super::ask::answer_prompts(req, scope, &prompts, &mut answers, true)
    };
    if let Err(e) = suite::check_ready(&project, &req, &scope, &failed, ask)
        && !allow_unresolved
    {
        match e {
            suite::NotReady::Ask(e) => fail!("{e} (or pass --allow-unresolved)"),
            suite::NotReady::Unresolved(names) => fail!(
                "unresolved variables: {names} (define them in the environment or pass --allow-unresolved)"
            ),
        }
        return ExitCode::from(3);
    }
    let Request::Http(http_req) = req else {
        fail!("sendito watch sends HTTP requests only");
        return ExitCode::from(3);
    };
    let mut ctx = ctx_for(&project, &env, &rel, true, false, Default::default());
    ctx.set_production(production, "watch");
    ctx.production_allowed = allow_production;
    type PrevResponse = (u16, Vec<u8>);
    let mut prev: Option<PrevResponse> = None;
    let mut was_match = false;
    let mut consecutive_failures = 0u32;
    let mut stop = std::pin::pin!(shutdown_signal());
    let mut next = tokio::time::Instant::now();
    loop {
        let now = tokio::time::Instant::now();
        if next > now {
            tokio::select! {
                _ = tokio::time::sleep_until(next) => {},
                _ = &mut stop => return ExitCode::SUCCESS,
            }
        }
        let outcome = tokio::select! {
            outcome = runner::exec_http(&ctx, &http_req, scope.clone(), errors.clone()) => outcome,
            _ = &mut stop => return ExitCode::SUCCESS,
        };
        match outcome.response {
            Ok(resp) => {
                consecutive_failures = 0;
                let body = outcome.raw_body.clone();
                let headers = resp.headers.clone();
                let status = resp.status;
                let ms = resp.timing.total.as_millis() as u64;
                let changed = prev
                    .as_ref()
                    .is_some_and(|(s, b)| *s != status || *b != body);
                let mut timing: Vec<(&str, Duration)> = Vec::new();
                timing.push(("total", resp.timing.total));
                timing.push(("ttfb", resp.timing.ttfb));
                timing.push(("download", resp.timing.download));
                if let Some(d) = resp.timing.dns {
                    timing.push(("dns", d));
                }
                if let Some(d) = resp.timing.connect {
                    timing.push(("connect", d));
                }
                if let Some(d) = resp.timing.tls {
                    timing.push(("tls", d));
                }
                let view = ResponseView {
                    status,
                    headers: &headers,
                    body: &body,
                    timing: &timing,
                };
                let mut matched = true;
                let mut cond_err: Option<String> = None;
                if let Some(cond) = &condition {
                    match cond.matches(&view, changed) {
                        Ok(v) => matched &= v,
                        Err(e) => cond_err = Some(e),
                    }
                }
                if let Some(expr) = when_jq.as_deref() {
                    match sendito_core::jq::eval_bool(expr, &body) {
                        Ok(v) => matched &= v,
                        Err(e) => cond_err = Some(e),
                    }
                }
                let matched = matched && cond_err.is_none();
                if let Some(e) = cond_err {
                    eprintln!("sendito: watch condition: {e}");
                    consecutive_failures += 1;
                    prev = Some((status, body));
                    if consecutive_failures >= 3 {
                        return ExitCode::from(2);
                    }
                } else {
                    println!(
                        "{}\t{}\t{}ms\t{}",
                        sendito_store::history::now_rfc3339(),
                        status,
                        ms,
                        if matched { "match" } else { "no match" }
                    );
                    if matched && !was_match {
                        if let Some(cmd) = exec.as_deref()
                            && !run_exec(cmd, status, ms, outcome.body_size, &rel, &env, &mut stop)
                                .await
                        {
                            return ExitCode::SUCCESS;
                        }
                        if exit_on_match {
                            return ExitCode::SUCCESS;
                        }
                    }
                    was_match = matched;
                    prev = Some((status, body));
                }
            }
            Err(e) => {
                eprintln!("sendito: watch: {e}");
                consecutive_failures += 1;
                if consecutive_failures >= 3 {
                    return ExitCode::from(2);
                }
            }
        }
        next = tokio::time::Instant::now() + Duration::from_secs(interval_s);
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {},
                _ = term.recv() => {},
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[allow(clippy::too_many_arguments)]
async fn run_exec(
    cmd: &str,
    status: u16,
    ms: u64,
    size: u64,
    path: &str,
    env: &Option<String>,
    stop: &mut std::pin::Pin<&mut impl std::future::Future<Output = ()>>,
) -> bool {
    let child = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .env("SENDITO_WATCH_STATUS", status.to_string())
        .env("SENDITO_WATCH_TIME_MS", ms.to_string())
        .env("SENDITO_WATCH_SIZE", size.to_string())
        .env("SENDITO_WATCH_PATH", path)
        .env("SENDITO_WATCH_ENV", env.as_deref().unwrap_or(""))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .output();
    let output = tokio::select! {
        out = child => out,
        _ = stop => {
            eprintln!("sendito: watch stopped");
            return false;
        },
    };
    match output {
        Ok(o) => {
            let mut err = std::io::stderr();
            let _ = err.write_all(&o.stdout);
            let _ = err.write_all(&o.stderr);
            if !o.status.success() {
                eprintln!(
                    "sendito: --exec exited with {}",
                    o.status
                        .code()
                        .map_or("signal".to_string(), |c| c.to_string())
                );
            }
        }
        Err(e) => eprintln!("sendito: --exec: {e}"),
    }
    true
}
