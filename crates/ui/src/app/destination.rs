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

/// A send that waits for the answer of the destination dialog: its scope
/// is ready, so the answer continues the same send. A new send would ask
/// the `$prompt` questions again and lose the previous response.
pub(super) struct HeldSend {
    scope: Scope,
    errors: Vec<String>,
    then: ScopeThen,
}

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
    /// list. Returns the send to start, or `None` when the send stops or
    /// waits for the answer: the dialog holds the send in `held_send`.
    pub(super) fn gate_destination(
        &mut self,
        then: ScopeThen,
        scope: Scope,
        errors: Vec<String>,
    ) -> Option<(Scope, Vec<String>, ScopeThen)> {
        let Some((tab, dest, resolved)) = self.untrusted_destination(&then, &scope) else {
            return Some((scope, errors, then));
        };
        // A send of another tab, or one behind a dialog the user works in,
        // does not get a dialog: it does not go out and the status says so.
        let active = self.tab().is_some_and(|t| t.id == tab);
        if !active || self.overlay.is_some() {
            self.stop_send(tab);
            self.set_status(
                "not sent: the destination is not in the trust list yet",
                StatusKind::Error,
            );
            return None;
        }
        // The send waits with its scope ready. A watch stops: its repeats
        // would ask again while the dialog is open.
        if let Some(t) = self.tab_by_id(tab) {
            t.watch = None;
        }
        let dialog = self.destination_dialog(&resolved, &dest, None);
        self.held_send = Some(HeldSend {
            scope,
            errors,
            then,
        });
        self.confirm_send(dialog);
        None
    }

    /// The destination of the send when the gate is on and the destination
    /// is not in the trust list: the tab, the destination and the request
    /// with its destination fields resolved (see [`destination_request`]).
    /// A destination with an unresolved variable is not a place: the "Send
    /// anyway" dialog handles that case.
    fn untrusted_destination(
        &self,
        then: &ScopeThen,
        scope: &Scope,
    ) -> Option<(u64, Destination, Request)> {
        if !self.project.config.ui.confirm_destination {
            return None;
        }
        let (tab, raw) = then.request();
        let resolved = destination_request(&raw, scope);
        let dest = self.destination_of(&resolved)?;
        if dest.id.contains("{{") || self.destination_trusted(&dest.id) {
            return None;
        }
        Some((tab, dest, resolved))
    }

    /// Continues the send that waited for the destination dialog.
    pub(super) fn continue_held_send(&mut self) {
        if let Some(HeldSend {
            scope,
            errors,
            then,
        }) = self.held_send.take()
        {
            self.start_with_scope(scope, errors, then);
        }
    }

    /// Ends the send that waited for the destination dialog: the user did
    /// not trust the destination.
    pub(super) fn cancel_held_send(&mut self) {
        if let Some(held) = self.held_send.take() {
            self.stop_send(held.then.request().0);
        }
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
