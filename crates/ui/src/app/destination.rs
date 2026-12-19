//! The destination gate: before the first send to a destination that is not
//! in the trust list (`[trust]` of the global config), a confirm dialog
//! shows where the request goes. A destination the user confirms is saved
//! and never asked about again.

use super::*;
use sendito_core::destination::{Destination, McpDest};
use sendito_core::model::{
    GrpcRequest, HttpRequest as HttpReq, McpOp, McpRequest, MqttRequest, Request, SseRequest,
    WebSocketRequest,
};
use sendito_core::vars::Scope;
use sendito_store::config::McpServer;

impl App {
    /// The destination of a resolved request, with the MCP servers of the
    /// collection config.
    pub(super) fn destination_of(&self, req: &Request) -> Option<Destination> {
        let servers = &self.project.config.mcp.servers;
        sendito_core::destination::destination(req, &|name| {
            servers.get(name).map(|s| match s {
                McpServer::Stdio(v) => McpDest::Stdio {
                    command: v.command.clone(),
                    args: v.args.clone(),
                },
                McpServer::Http(v) => McpDest::Http { url: v.url.clone() },
            })
        })
    }

    /// The trust list of the global config already has this destination.
    pub(super) fn destination_trusted(&self, id: &str) -> bool {
        self.project.config.trust.hosts.iter().any(|h| h == id)
    }

    /// Saves a destination in the trust list: in the config in memory, then
    /// in the global config file. A write that fails sends anyway and says
    /// so; the destination stays trusted for this session.
    pub(super) fn trust_destination(&mut self, id: &str) {
        if self.destination_trusted(id) {
            return;
        }
        self.project.config.trust.hosts.push(id.to_string());
        let Some(path) = self.project.global_config.clone() else {
            self.set_status(
                format!("{id} is not saved: there is no global config file"),
                StatusKind::Warn,
            );
            return;
        };
        let value = toml::Value::Array(
            self.project
                .config
                .trust
                .hosts
                .iter()
                .map(|h| toml::Value::String(h.clone()))
                .collect(),
        );
        if let Err(e) = sendito_store::config::set_value(&path, "trust", "hosts", Some(value)) {
            self.set_status(
                format!("{id} is not saved to the trust list: {e}"),
                StatusKind::Warn,
            );
        }
    }

    /// Asks before the first send to a destination that is not in the trust
    /// list. `req` carries the resolved destination fields (see
    /// [`destination_request`]). Returns `false` when the dialog opened; the
    /// caller stops. A destination with an unresolved variable is not a
    /// place: the "Send anyway" dialog handles that case.
    pub(super) fn gate_destination(&mut self, tab: u64, req: &Request) -> bool {
        if !self.project.config.ui.confirm_destination {
            return true;
        }
        let Some(dest) = self.destination_of(req) else {
            return true;
        };
        if dest.id.contains("{{") || self.destination_trusted(&dest.id) {
            return true;
        }
        // The scope task of the send ends here: the ask replaces it. A send
        // of another tab, or one behind a dialog the user works in, does not
        // get a dialog: it does not go out and the status says so.
        let active = self.tab().is_some_and(|t| t.id == tab);
        if let Some(t) = self.tab_by_id(tab) {
            t.running = None;
            t.watch = None;
            if t.response
                .as_ref()
                .is_some_and(|r| r.summary.status.is_empty())
            {
                t.response = None;
            }
        }
        if !active || self.overlay.is_some() {
            self.set_status(
                "not sent: the destination is not in the trust list yet",
                StatusKind::Error,
            );
            return false;
        }
        self.overlay = Some(Overlay::Confirm(self.destination_dialog(req, &dest, None)));
        false
    }

    /// The dialog for one unknown destination. `run` is `Some` while a run
    /// tab checks its requests: the tab, the request it asks about and the
    /// requests the user already dropped.
    pub(super) fn destination_dialog(
        &self,
        req: &Request,
        dest: &Destination,
        run: Option<(u64, String, Vec<String>)>,
    ) -> Confirm {
        let mut message = format!("{}\n", request_line(req));
        match &dest.command {
            Some(command) => message.push_str(&format!("Command {command}\n")),
            None => message.push_str(&format!(
                "Host {} · port {} · TLS {}\n",
                dest.host,
                dest.port.unwrap_or_default(),
                if dest.tls { "yes" } else { "no" }
            )),
        }
        message.push_str("First send to this destination.");
        Confirm::new(
            "Confirm destination",
            message,
            vec!["Send".into(), "Cancel".into()],
            ConfirmAction::SendNewDestination {
                destination: dest.id.clone(),
                run,
            },
        )
    }
}

/// The request with its destination fields resolved: the gate asks about
/// the place the loaded values name, not the `{{variable}}` text.
pub(super) fn destination_request(req: &Request, scope: &Scope) -> Request {
    let url = |text: &String| scope.render(text).text;
    match req {
        Request::Http(r) => Request::Http(HttpReq {
            url: url(&r.url),
            ..r.clone()
        }),
        Request::Sse(r) => Request::Sse(SseRequest {
            url: url(&r.url),
            ..r.clone()
        }),
        Request::Ws(r) => Request::Ws(WebSocketRequest {
            url: url(&r.url),
            ..r.clone()
        }),
        Request::Mqtt(r) => Request::Mqtt(MqttRequest {
            url: url(&r.url),
            ..r.clone()
        }),
        Request::Grpc(r) => Request::Grpc(GrpcRequest {
            target: url(&r.target),
            ..r.clone()
        }),
        Request::Mcp(r) => Request::Mcp(McpRequest {
            server: url(&r.server),
            ..r.clone()
        }),
    }
}

/// The request on one line: its method or operation and its target.
pub(super) fn request_line(req: &Request) -> String {
    match req {
        Request::Http(r) => format!("{} {}", r.method, r.url),
        Request::Sse(r) => format!("SSE {}", r.url),
        Request::Ws(r) => format!("WS {}", r.url),
        Request::Mqtt(r) => format!("MQTT {}", r.url),
        Request::Grpc(r) => format!("{}/{} @ {}", r.service, r.method, r.target),
        Request::Mcp(r) => format!(
            "MCP {} {} @ server \"{}\"",
            op_noun(r.op),
            r.target(),
            r.server
        ),
    }
}

/// What an MCP request asks for, as a word.
fn op_noun(op: McpOp) -> &'static str {
    match op {
        McpOp::Tool => "tool",
        McpOp::Resource => "resource",
        McpOp::Prompt => "prompt",
    }
}
