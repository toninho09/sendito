//! The destination a request connects to: the scheme, host and port of the
//! first network hop, as the request file defines it. The UI asks before the
//! first send to a destination it has not saved in its trust list.

use crate::model::Request;

/// The server side of an MCP request, as the config has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpDest {
    /// A server started as a child process: no network endpoint.
    Stdio { command: String, args: Vec<String> },
    /// A Streamable HTTP server: a base URL.
    Http { url: String },
}

/// Where a request goes. `id` is the identity the UI stores in its trust
/// list; a change of scheme, host, port or command makes a new destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    /// The identity saved in the trust list, e.g. `https://api.example.com:443`.
    pub id: String,
    /// The host, without a port.
    pub host: String,
    /// The port on the wire, or the one the runner uses when the request
    /// has none. `None` for a stdio MCP server.
    pub port: Option<u16>,
    pub tls: bool,
    /// The one-line command of a stdio MCP server.
    pub command: Option<String>,
}

/// The default port of plain-text URLs.
const PLAIN_PORT: u16 = 80;
/// The default port of TLS URLs.
const TLS_PORT: u16 = 443;

/// The destination of `req`. `mcp` looks a request's server up in the
/// config; a server it does not know has no destination. A request whose
/// target is empty has no destination either.
pub fn destination(req: &Request, mcp: &dyn Fn(&str) -> Option<McpDest>) -> Option<Destination> {
    match req {
        Request::Http(r) => web_destination(&r.url),
        Request::Sse(r) => web_destination(&r.url),
        Request::Ws(r) => ws_destination(&r.url, r.options.tls),
        Request::Grpc(r) => grpc_destination(&r.target, r.tls),
        Request::Mqtt(r) => mqtt_destination(&r.url),
        Request::Mcp(r) => mcp_destination(r, mcp),
    }
}

/// The URL destination of an HTTP or SSE request. A URL without a scheme
/// uses `http://`, like the runner does.
fn web_destination(url: &str) -> Option<Destination> {
    let (tls, rest) = split_scheme(url.trim(), &[("https://", true), ("http://", false)])?;
    let tls = tls.unwrap_or(false);
    let (host, port) = authority(rest, if tls { TLS_PORT } else { PLAIN_PORT })?;
    Some(Destination {
        id: endpoint_id(if tls { "https" } else { "http" }, &host, port),
        host,
        port: Some(port),
        tls,
        command: None,
    })
}

/// The destination of a WebSocket request. A URL scheme wins over the
/// `tls` option; a URL without a scheme uses it.
fn ws_destination(url: &str, option_tls: bool) -> Option<Destination> {
    let (tls, rest) = split_scheme(
        url.trim(),
        &[
            ("wss://", true),
            ("https://", true),
            ("ws://", false),
            ("http://", false),
        ],
    )?;
    let tls = tls.unwrap_or(option_tls);
    let (host, port) = authority(rest, if tls { TLS_PORT } else { PLAIN_PORT })?;
    Some(Destination {
        id: endpoint_id(if tls { "wss" } else { "ws" }, &host, port),
        host,
        port: Some(port),
        tls,
        command: None,
    })
}

/// The destination of a gRPC call: its `target` (`host:port`, optionally
/// prefixed with a scheme) and its `tls` option. A target without a port
/// uses the TLS default.
fn grpc_destination(target: &str, option_tls: bool) -> Option<Destination> {
    let (tls, rest) = split_scheme(
        target.trim(),
        &[
            ("https://", true),
            ("grpcs://", true),
            ("http://", false),
            ("grpc://", false),
        ],
    )?;
    let tls = tls.unwrap_or(option_tls);
    let rest = rest.trim_end_matches('/');
    let (host, port) = authority(rest, if tls { TLS_PORT } else { PLAIN_PORT })?;
    Some(Destination {
        id: endpoint_id(if tls { "grpcs" } else { "grpc" }, &host, port),
        host,
        port: Some(port),
        tls,
        command: None,
    })
}

/// The destination of an MQTT request: `mqtt://host[:port]` or
/// `mqtts://host[:port]`, with the default ports of `crate::resolve`.
fn mqtt_destination(url: &str) -> Option<Destination> {
    let target = crate::resolve::mqtt_target(url).ok()?;
    let scheme = if target.tls { "mqtts" } else { "mqtt" };
    Some(Destination {
        id: endpoint_id(scheme, &target.host, target.port),
        host: target.host,
        port: Some(target.port),
        tls: target.tls,
        command: None,
    })
}

/// The destination of an MCP request: the base URL of a Streamable HTTP
/// server, or `stdio:` plus the command line of a child-process server.
fn mcp_destination(
    req: &crate::model::McpRequest,
    mcp: &dyn Fn(&str) -> Option<McpDest>,
) -> Option<Destination> {
    let name = req.server.trim();
    if name.is_empty() {
        return None;
    }
    match mcp(name)? {
        McpDest::Http { url } => web_destination(&url),
        McpDest::Stdio { command, args } => {
            let command = command.trim();
            if command.is_empty() {
                return None;
            }
            let mut line = format!("stdio:{command}");
            for arg in &args {
                line.push(' ');
                line.push_str(arg);
            }
            Some(Destination {
                id: line.clone(),
                host: String::new(),
                port: None,
                tls: false,
                command: Some(line),
            })
        }
    }
}

/// Splits a leading scheme, whatever its case, like `crate::resolve`.
/// Returns `None` for another scheme, `Some((None, rest))` without one.
/// Each entry is `(scheme, is TLS)`.
fn split_scheme<'a>(url: &'a str, schemes: &[(&str, bool)]) -> Option<(Option<bool>, &'a str)> {
    for (scheme, tls) in schemes {
        if url
            .get(..scheme.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
        {
            return Some((Some(*tls), &url[scheme.len()..]));
        }
    }
    if url.contains("://") {
        return None;
    }
    Some((None, url))
}

/// Splits `host[:port]` out of an authority: the part before the first
/// `/`, `?` or `#`, without the credentials before `@`. IPv6 hosts keep
/// their brackets. The host is lowercase, so one host has one identity.
/// An empty port is the default port. `None` without a host.
fn authority(rest: &str, default_port: u16) -> Option<(String, u16)> {
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    // The credentials stay out: the trust list names the host only.
    let authority = rest[..end].rsplit('@').next().unwrap_or_default();
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let (host, after) = inner.split_once(']')?;
        (
            format!("[{}]", host.to_ascii_lowercase()),
            after.strip_prefix(':'),
        )
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host.to_ascii_lowercase(), Some(port)),
            None => (authority.to_ascii_lowercase(), None),
        }
    };
    if host.is_empty() {
        return None;
    }
    let port = match port {
        None | Some("") => default_port,
        Some(text) => text.parse().ok()?,
    };
    Some((host, port))
}

/// `scheme://host:port`, the identity of a network destination.
fn endpoint_id(scheme: &str, host: &str, port: u16) -> String {
    format!("{scheme}://{host}:{port}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        GrpcRequest, HttpRequest, McpOp, McpRequest, MqttRequest, SseRequest, WebSocketRequest,
    };

    fn no_mcp(_: &str) -> Option<McpDest> {
        None
    }

    fn of(req: Request) -> Option<Destination> {
        destination(&req, &no_mcp)
    }

    fn http(url: &str) -> Request {
        Request::Http(HttpRequest {
            url: url.into(),
            ..Default::default()
        })
    }

    #[test]
    fn http_uses_the_url_and_its_default_port() {
        let d = of(http("https://api.example.com/v1/users")).unwrap();
        assert_eq!(
            d,
            Destination {
                id: "https://api.example.com:443".into(),
                host: "api.example.com".into(),
                port: Some(443),
                tls: true,
                command: None,
            }
        );
    }

    #[test]
    fn http_without_a_scheme_is_plain() {
        let d = of(http("api.example.com:8080/v1")).unwrap();
        assert_eq!(d.id, "http://api.example.com:8080");
        assert!(!d.tls);
    }

    #[test]
    fn http_keeps_a_missing_port_out_of_the_host() {
        let d = of(http("http://api.example.com/v1?x=1")).unwrap();
        assert_eq!(d.id, "http://api.example.com:80");
    }

    #[test]
    fn sse_and_ws_share_the_url_rules() {
        let d = of(Request::Sse(SseRequest {
            url: "https://s.example.com/events".into(),
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(d.id, "https://s.example.com:443");
        let d = of(Request::Ws(WebSocketRequest {
            url: "ws://relay.example.com:9000/stream".into(),
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(d.id, "ws://relay.example.com:9000");
    }

    #[test]
    fn ws_without_a_scheme_uses_the_tls_option() {
        let mut r = WebSocketRequest {
            url: "relay.example.com".into(),
            ..Default::default()
        };
        let d = of(Request::Ws(r.clone())).unwrap();
        assert_eq!(d.id, "ws://relay.example.com:80");
        r.options.tls = true;
        let d = of(Request::Ws(r)).unwrap();
        assert_eq!(d.id, "wss://relay.example.com:443");
    }

    #[test]
    fn grpc_reads_the_target_and_the_tls_option() {
        let d = of(Request::Grpc(GrpcRequest {
            target: "api.example.com:50051".into(),
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(d.id, "grpc://api.example.com:50051");
        let d = of(Request::Grpc(GrpcRequest {
            target: "grpcs://api.example.com".into(),
            tls: true,
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(d.id, "grpcs://api.example.com:443");
    }

    #[test]
    fn mqtt_uses_the_broker_ports() {
        let d = of(Request::Mqtt(MqttRequest {
            url: "mqtt://broker.local".into(),
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(d.id, "mqtt://broker.local:1883");
        let d = of(Request::Mqtt(MqttRequest {
            url: "mqtts://broker.local:8885".into(),
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(d.id, "mqtts://broker.local:8885");
    }

    #[test]
    fn an_mcp_http_server_uses_its_config_url() {
        let servers = |name: &str| {
            (name == "remote").then(|| McpDest::Http {
                url: "http://mcp.example.com/mcp".into(),
            })
        };
        let d = destination(
            &Request::Mcp(McpRequest {
                server: "remote".into(),
                ..Default::default()
            }),
            &servers,
        )
        .unwrap();
        assert_eq!(d.id, "http://mcp.example.com:80");
    }

    #[test]
    fn an_mcp_stdio_server_is_its_command_line() {
        let servers = |_: &str| {
            Some(McpDest::Stdio {
                command: "npx".into(),
                args: vec!["-y".into(), "@acme/server".into()],
            })
        };
        let d = destination(
            &Request::Mcp(McpRequest {
                server: "local".into(),
                op: McpOp::Tool,
                ..Default::default()
            }),
            &servers,
        )
        .unwrap();
        assert_eq!(d.id, "stdio:npx -y @acme/server");
        assert_eq!(d.command.as_deref(), Some("stdio:npx -y @acme/server"));
        assert_eq!(d.port, None);
    }

    #[test]
    fn an_unknown_or_empty_mcp_server_has_no_destination() {
        let r = Request::Mcp(McpRequest::default());
        assert_eq!(destination(&r, &no_mcp), None);
    }

    #[test]
    fn an_empty_or_foreign_url_has_no_destination() {
        assert_eq!(of(http("")), None);
        assert_eq!(of(http("ftp://files.example.com")), None);
    }

    #[test]
    fn an_ipv6_host_keeps_its_brackets() {
        let d = of(http("http://[::1]:8080/x")).unwrap();
        assert_eq!(d.id, "http://[::1]:8080");
        assert_eq!(d.host, "[::1]");
    }

    #[test]
    fn one_host_has_one_identity() {
        // The case of the scheme and the host does not make a destination.
        assert_eq!(
            of(http("HTTPS://API.Example.com/v1")).unwrap().id,
            "https://api.example.com:443"
        );
        // The credentials stay out of the trust list.
        let d = of(http("http://user:secret@api.example.com/v1")).unwrap();
        assert_eq!(d.id, "http://api.example.com:80");
        assert!(!d.host.contains("secret"));
        // An empty port is the default port.
        assert_eq!(
            of(http("http://api.example.com:/v1")).unwrap().id,
            "http://api.example.com:80"
        );
    }
}
