//! Stable request fingerprint and the production confirmation rule.

use sha2::{Digest, Sha256};

use crate::model::{HttpRequest, Request};

/// A stable hash of the request identity, without variable values or body.
///
/// The hash covers the kind, the environment and the target template, so
/// renaming a request or changing variable values keeps the same profile.
pub fn request_fingerprint(req: &Request, env: Option<&str>) -> String {
    let mut h = Sha256::new();
    h.update(env.unwrap_or("").as_bytes());
    h.update([0]);
    let target = match req {
        Request::Http(h) => format!(
            "http|{}|{}",
            h.method.trim().to_ascii_uppercase(),
            h.url.trim()
        ),
        Request::Grpc(g) => format!(
            "grpc|{}|{}|{}",
            g.target.trim(),
            g.service.trim(),
            g.method.trim()
        ),
        Request::Ws(w) => format!("ws|{}", w.url.trim()),
        Request::Sse(s) => format!("sse|{}", s.url.trim()),
        Request::Mqtt(m) => format!("mqtt|{}", m.url.trim()),
        Request::Mcp(m) => format!(
            "mcp|{}|{}|{}|{}",
            m.server.trim(),
            m.op.as_str(),
            m.tool.trim(),
            m.uri.trim()
        ),
    };
    h.update(target.as_bytes());
    let digest = h.finalize();
    digest.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// True when an HTTP request uses `POST`, `PUT`, `PATCH` or `DELETE`, or a
/// method that still contains a template placeholder.
pub fn needs_production_confirmation(req: &Request) -> bool {
    let Request::Http(HttpRequest { method, .. }) = req else {
        return false;
    };
    let m = method.trim();
    if m.contains("{{") {
        return true;
    }
    matches!(
        m.to_ascii_uppercase().as_str(),
        "POST" | "PUT" | "PATCH" | "DELETE"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_ignores_variable_values_and_follows_target() {
        let mut a = Request::new_http();
        let Request::Http(h) = &mut a else { return };
        h.method = "GET".into();
        h.url = "https://example.com/{{id}}".into();
        let b = a.clone();
        assert_eq!(
            request_fingerprint(&a, Some("local")),
            request_fingerprint(&b, Some("local"))
        );
        assert_ne!(
            request_fingerprint(&a, Some("local")),
            request_fingerprint(&a, Some("prod"))
        );
        let Request::Http(h) = &mut a else { return };
        h.method = "POST".into();
        assert_ne!(
            request_fingerprint(&a, Some("local")),
            request_fingerprint(&b, Some("local"))
        );
    }

    #[test]
    fn production_rule_covers_http_mutation_only() {
        let method = |m: &str| {
            let mut r = Request::new_http();
            if let Request::Http(h) = &mut r {
                h.method = m.into();
            }
            needs_production_confirmation(&r)
        };
        assert!(!method("GET"));
        assert!(method("post"));
        assert!(method("{{method}}"));
        assert!(!needs_production_confirmation(&Request::new_grpc()));
    }
}
