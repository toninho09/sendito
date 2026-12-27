//! A small coffee shop API for demos: HTTP routes, an SSE stream and an MCP
//! endpoint on one TLS listener. The landing page frames (`site/frames/`) show
//! its responses, so the data is fixed.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;

/// How long the shop thinks before it answers, so a timing view has a wait.
const THINK: Duration = Duration::from_millis(38);

/// The states of an order, in the order the event stream sends them.
pub const ORDER_STATES: [&str; 5] = ["received", "grinding", "brewing", "pouring", "ready"];

pub struct Shop {
    port: u16,
    task: tokio::task::JoinHandle<()>,
}

impl Shop {
    /// The base URL. It has a host name, so a request does a DNS lookup.
    pub fn url(&self) -> String {
        format!("https://localhost:{}", self.port)
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Starts the shop over TLS with the server certificate of `certs`.
pub async fn start(
    certs: &crate::tls::TestCerts,
) -> Result<Shop, Box<dyn std::error::Error + Send + Sync>> {
    let cfg = crate::tls::server_config(certs, false, false)?;
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(cfg));
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let task = tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                if let Ok(sock) = acceptor.accept(sock).await {
                    let _ = serve(sock).await;
                }
            });
        }
    });
    Ok(Shop { port, task })
}

/// Answers one request and closes the connection.
async fn serve<S: AsyncRead + AsyncWrite + Unpin>(mut sock: S) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let (head, body) = loop {
        let n = sock.read(&mut tmp).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        let text = String::from_utf8_lossy(&buf).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = head
            .to_ascii_lowercase()
            .lines()
            .find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok())
            .unwrap_or(0usize);
        if body.len() >= length {
            break (head.to_string(), body.to_string());
        }
    };
    tokio::time::sleep(THINK).await;
    let mut words = head.split_whitespace();
    let method = words.next().unwrap_or_default();
    let target = words.next().unwrap_or_default();
    let path = target.split('?').next().unwrap_or_default();
    if path == "/orders/ord_1042/events" {
        return events(&mut sock).await;
    }
    let (status, answer) = respond(method, path, &body);
    let answer = answer.map(|v| v.to_string()).unwrap_or_default();
    sock.write_all(
        format!(
            "HTTP/1.1 {status}\r\nServer: moka\r\nContent-Type: application/json\r\n\
             Cache-Control: no-store\r\nX-Request-Id: req_7f3a91\r\nX-RateLimit-Remaining: 58\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        )
        .as_bytes(),
    )
    .await?;
    sock.shutdown().await
}

/// The status events of one order, then the end of the stream.
async fn events<S: AsyncWrite + Unpin>(sock: &mut S) -> std::io::Result<()> {
    sock.write_all(
        b"HTTP/1.1 200 OK\r\nServer: moka\r\nContent-Type: text/event-stream\r\n\
          Cache-Control: no-store\r\nConnection: close\r\n\r\n",
    )
    .await?;
    for (i, state) in ORDER_STATES.iter().enumerate() {
        let data = json!({ "order": "ord_1042", "status": state, "eta_s": 240 - 60 * i });
        sock.write_all(format!("id: {}\nevent: status\ndata: {data}\n\n", i + 1).as_bytes())
            .await?;
        sock.flush().await?;
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    sock.shutdown().await
}

fn respond(method: &str, path: &str, body: &str) -> (&'static str, Option<Value>) {
    match (method, path) {
        ("GET", "/health") => ("200 OK", Some(json!({ "status": "ok" }))),
        ("GET", "/menu") => ("200 OK", Some(menu())),
        ("POST", "/login") => (
            "200 OK",
            Some(json!({ "access_token": "moka-demo-token", "expires_in": 3600 })),
        ),
        ("POST", "/orders") => ("201 Created", Some(order("received"))),
        ("GET", "/orders/ord_1042") => ("200 OK", Some(order("ready"))),
        ("DELETE", "/orders/ord_1042") => ("204 No Content", None),
        ("POST", "/mcp") => mcp(body),
        _ => ("404 Not Found", Some(json!({ "error": "not found" }))),
    }
}

fn order(status: &str) -> Value {
    json!({
        "id": "ord_1042",
        "status": status,
        "items": [
            { "sku": "flat-white", "qty": 2, "price": 4.5 },
            { "sku": "cardamom-bun", "qty": 1, "price": 3.75 }
        ],
        "total": 12.75,
        "currency": "EUR",
        "pickup": { "name": "Ana", "ready_in_s": 240 }
    })
}

fn menu() -> Value {
    let item = |sku: &str, kind: &str, price: f64, available: bool| json!({ "sku": sku, "kind": kind, "price": price, "available": available });
    json!({
        "shop": "Moka",
        "items": [
            item("espresso", "coffee", 2.5, true),
            item("flat-white", "coffee", 4.5, true),
            item("cold-brew", "coffee", 5.0, false),
            item("matcha", "tea", 5.5, true),
            item("cardamom-bun", "bakery", 3.75, true),
            item("banana-bread", "bakery", 4.0, false)
        ]
    })
}

/// The MCP endpoint: one tool that suggests a drink.
fn mcp(body: &str) -> (&'static str, Option<Value>) {
    let msg: Value = serde_json::from_str(body).unwrap_or_default();
    let Some(id) = msg.get("id") else {
        return ("202 Accepted", None);
    };
    let result = match msg["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": msg["params"]["protocolVersion"],
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "moka", "version": "1.0.0" }
        }),
        "tools/list" => json!({ "tools": [{
            "name": "suggest_drink",
            "description": "Suggests a drink for the time and the mood",
            "inputSchema": {
                "type": "object",
                "properties": { "hour": { "type": "integer" }, "mood": { "type": "string" } }
            }
        }] }),
        "tools/call" => {
            let drink = json!({
                "sku": "flat-white",
                "shots": 2,
                "why": "It is Monday, and the deploy is at ten."
            });
            json!({
                "content": [{ "type": "text", "text": drink.to_string() }],
                "structuredContent": drink
            })
        }
        method => {
            let error = json!({ "code": -32601, "message": format!("no {method}") });
            return (
                "200 OK",
                Some(json!({ "jsonrpc": "2.0", "id": id, "error": error })),
            );
        }
    };
    (
        "200 OK",
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
    )
}
