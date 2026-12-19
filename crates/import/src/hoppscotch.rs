//! Hoppscotch collection and environment import.
//!
//! Imported: folders (nested), requests (method, endpoint, params, headers,
//! bodies, basic/bearer/API-key auth with inheritance), saved responses as
//! examples, collection and environment variables. The `<<var>>` templates
//! become `{{var}}`. Everything else is listed in [`ImportResult::skipped`]
//! with a reason. The format is Hoppscotch's own JSON schema
//! (`packages/hoppscotch-data` in the Hoppscotch repository): a collection is
//! `{ v: <number>, name, folders[], requests[] }` (an export wraps one or more
//! collections in a JSON array) and an environment is
//! `{ v: <number>, name, variables[] }`.

use serde_json::Value;

use sendito_core::model::*;
use sendito_store::examples::Example;

use crate::{ImportEnvironment, ImportFolder, ImportResult, Skipped};

struct Ctx {
    skipped: Vec<Skipped>,
}

impl Ctx {
    fn skip(&mut self, item: &str, reason: impl Into<String>) {
        self.skipped.push(Skipped {
            item: item.to_string(),
            reason: reason.into(),
        });
    }

    /// One entry per (item, reason).
    fn dedup(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.skipped
            .retain(|s| seen.insert((s.item.clone(), s.reason.clone())));
    }
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        _ => String::new(),
    }
}

fn get_str(v: &Value, k: &str) -> String {
    v.get(k).map(s).unwrap_or_default()
}

fn name_of(v: &Value) -> String {
    let n = get_str(v, "name");
    if n.trim().is_empty() {
        "Untitled".into()
    } else {
        n
    }
}

/// Converts Hoppscotch's `<<var>>` templates to Sendito's `{{var}}`.
fn templ(text: &str, item: &str, ctx: &mut Ctx) -> String {
    if !text.contains("<<") {
        return text.to_string();
    }
    let out = replace_templates(text);
    if out != text {
        ctx.skip(item, "its <<var>> templates became {{var}} templates");
    }
    out
}

fn replace_templates(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("<<") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 2..];
        match after.find(">>") {
            Some(end) => {
                out.push_str("{{");
                out.push_str(after[..end].trim());
                out.push_str("}}");
                rest = &after[end + 2..];
            }
            None => {
                out.push_str("<<");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `{ key, value, active }` lists. An absent `active` is enabled.
fn kv(v: Option<&Value>) -> Vec<KeyValue> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|e| {
                    let mut kv = KeyValue::new(get_str(e, "key"), get_str(e, "value"));
                    kv.enabled = e.get("active").and_then(Value::as_bool).unwrap_or(true);
                    kv
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Converts a Hoppscotch auth object. `None` means "inherit".
fn auth(v: Option<&Value>, item: &str, ctx: &mut Ctx) -> Option<Auth> {
    let v = v?.as_object()?;
    let t = v.get("authType").map(s).unwrap_or_default();
    let g = |k: &str| v.get(k).map(s).unwrap_or_default();
    let active = v.get("authActive").and_then(Value::as_bool).unwrap_or(true);
    if !active && t != "none" && t != "inherit" && !t.is_empty() {
        ctx.skip(
            item,
            format!("its {t} auth was switched off in Hoppscotch; the request has no auth"),
        );
        return Some(Auth::None);
    }
    match t.as_str() {
        "" | "none" => Some(Auth::None),
        "inherit" => None,
        "basic" => Some(Auth::Basic {
            username: templ(&g("username"), item, ctx),
            password: templ(&g("password"), item, ctx),
        }),
        "bearer" => Some(Auth::Bearer {
            token: templ(&g("token"), item, ctx),
        }),
        "api-key" => Some(Auth::ApiKey {
            key: templ(&g("key"), item, ctx),
            value: templ(&g("value"), item, ctx),
            location: if g("addTo") == "QUERY_PARAMS" {
                ApiKeyLocation::Query
            } else {
                ApiKeyLocation::Header
            },
        }),
        other => {
            ctx.skip(
                item,
                format!("its \"{other}\" auth is not supported, so the request has no auth"),
            );
            Some(Auth::None)
        }
    }
}

fn body_of(v: Option<&Value>, item: &str, ctx: &mut Ctx) -> Body {
    let Some(b) = v.filter(|b| b.is_object()) else {
        return Body::None;
    };
    let ct = get_str(b, "contentType");
    match ct.as_str() {
        "" => Body::None,
        "application/json"
        | "application/ld+json"
        | "application/hal+json"
        | "application/vnd.api+json" => Body::Json {
            text: templ(&get_str(b, "body"), item, ctx),
        },
        "application/x-www-form-urlencoded" => {
            let text = templ(&get_str(b, "body"), item, ctx);
            if text.is_empty() {
                Body::None
            } else {
                // The export stores the body as one string, so the fields are
                // not editable one by one; the text goes on the wire as is.
                ctx.skip(
                    item,
                    "its urlencoded body is kept as raw text (the export stores it as one string)",
                );
                Body::Raw {
                    content_type: ct,
                    text,
                }
            }
        }
        "multipart/form-data" => {
            let mut parts = Vec::new();
            for e in b
                .get("body")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let name = get_str(e, "key");
                let enabled = e.get("active").and_then(Value::as_bool).unwrap_or(true);
                if e.get("isFile").and_then(Value::as_bool) == Some(true) {
                    // The export stores no file path; the value is not one.
                    ctx.skip(
                        item,
                        format!(
                            "file part \"{name}\" has no file path in the export; \
                             imported with an empty path"
                        ),
                    );
                    parts.push(MultipartPart {
                        name,
                        kind: PartKind::File {
                            path: String::new(),
                            filename: None,
                        },
                        content_type: String::new(),
                        enabled,
                    });
                } else {
                    parts.push(MultipartPart {
                        name,
                        kind: PartKind::Text {
                            value: templ(&get_str(e, "value"), item, ctx),
                        },
                        content_type: String::new(),
                        enabled,
                    });
                }
            }
            Body::Multipart { parts }
        }
        "application/octet-stream" => {
            ctx.skip(
                item,
                "its binary body is not in the export (Hoppscotch stores no file path)",
            );
            Body::None
        }
        other => Body::Raw {
            content_type: other.to_string(),
            text: templ(&get_str(b, "body"), item, ctx),
        },
    }
}

/// The saved responses of a request (`responses`, a `{ id: response }` map).
fn examples(v: Option<&Value>) -> Vec<Example> {
    v.and_then(Value::as_object)
        .map(|m| {
            m.values()
                .map(|r| {
                    let status = r.get("code").and_then(Value::as_u64).unwrap_or(200) as u16;
                    let reason = get_str(r, "status");
                    let name = get_str(r, "name");
                    Example {
                        name: if name.trim().is_empty() {
                            Example::default_name(status, &reason)
                        } else {
                            name
                        },
                        status,
                        reason,
                        headers: r
                            .get("headers")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .map(|h| (get_str(h, "key"), get_str(h, "value")))
                            .filter(|(k, _)| !k.is_empty())
                            .collect(),
                        body: get_str(r, "body").into_bytes(),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn has_scripts(v: &Value) -> bool {
    !get_str(v, "preRequestScript").trim().is_empty() || !get_str(v, "testScript").trim().is_empty()
}

fn request(item: &Value, path: &str, ctx: &mut Ctx) -> Option<Request> {
    // A GraphQL request has `query` and `url` and no `endpoint`.
    if item.get("endpoint").is_none() {
        if item.get("query").is_some() && item.get("url").is_some() {
            ctx.skip(
                path,
                "it is a GraphQL request; Sendito imports HTTP requests only",
            );
        } else {
            ctx.skip(path, "the request has no endpoint");
        }
        return None;
    }
    let method = {
        let m = get_str(item, "method");
        if m.is_empty() {
            "GET".into()
        } else {
            m.to_ascii_uppercase()
        }
    };
    let url = templ(&get_str(item, "endpoint"), path, ctx);
    let auth = auth(item.get("auth"), path, ctx).unwrap_or_default();
    let body = body_of(item.get("body"), path, ctx);
    let description = get_str(item, "description");
    if has_scripts(item) {
        ctx.skip(
            path,
            "its scripts were not imported (Sendito runs no JavaScript; rebuild checks in the Scripts tab)",
        );
    }
    for var in item
        .get("requestVariables")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let key = get_str(var, "key");
        if key.is_empty() {
            continue;
        }
        ctx.skip(
            path,
            format!("its request variable \"{key}\" was not imported; set it in an environment"),
        );
    }
    Some(Request::Http(HttpRequest {
        method,
        url,
        params: kv(item.get("params")),
        headers: kv(item.get("headers")),
        body,
        auth,
        options: HttpOptions::default(),
        origin: None,
        common: RequestCommon {
            description,
            ..Default::default()
        },
    }))
}

fn folder(v: &Value, path: &str, auth_of: Auth, top: bool, ctx: &mut Ctx) -> ImportFolder {
    let mut f = ImportFolder {
        name: name_of(v),
        ..Default::default()
    };
    f.settings.auth = auth_of;
    f.settings.description = get_str(v, "description");
    // The root's variables become collection variables; a nested collection's
    // ones would need a per-folder scope Sendito does not have.
    if !top
        && v.get("variables")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
    {
        ctx.skip(
            path,
            "its collection variables were not imported; set them in an environment (F4)",
        );
    }
    if has_scripts(v) {
        ctx.skip(
            path,
            "its scripts were not imported (Sendito runs no JavaScript; rebuild checks in the Scripts tab)",
        );
    }
    let child = |name: &str| {
        if path.is_empty() {
            name.to_string()
        } else {
            format!("{path} / {name}")
        }
    };
    for sub in v
        .get("folders")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let spath = child(&name_of(sub));
        let auth = auth(sub.get("auth"), &spath, ctx).unwrap_or_default();
        f.folders.push(folder(sub, &spath, auth, false, ctx));
    }
    for item in v
        .get("requests")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let rpath = child(&name_of(item));
        if let Some(req) = request(item, &rpath, ctx) {
            let ex = examples(item.get("responses"));
            if !ex.is_empty() {
                f.examples.insert(f.requests.len(), ex);
            }
            f.requests.push((name_of(item), req));
        }
    }
    f
}

/// The variables of the top collection: the current value is in use, an empty
/// one falls back to the initial value, which older versions store as `value`.
fn collection_variables(v: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for var in v
        .get("variables")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let key = get_str(var, "key");
        if key.is_empty() {
            continue;
        }
        let current = get_str(var, "currentValue");
        let initial = get_str(var, "initialValue");
        let value = if !current.is_empty() {
            current
        } else if !initial.is_empty() {
            initial
        } else {
            get_str(var, "value")
        };
        out.push((key, value));
    }
    out
}

/// A Hoppscotch collection: `v` (a number), `name` and `requests`/`folders`.
pub fn is_collection(v: &Value) -> bool {
    if v.is_object() {
        return is_collection_object(v);
    }
    v.as_array()
        .and_then(|a| a.first())
        .is_some_and(is_collection_object)
}

fn is_collection_object(v: &Value) -> bool {
    v.get("v").and_then(Value::as_u64).is_some()
        && v.get("name").and_then(Value::as_str).is_some()
        && (v.get("requests").and_then(Value::as_array).is_some()
            || v.get("folders").and_then(Value::as_array).is_some())
}

/// A Hoppscotch environment: `v` (a number), `name` and `variables`. Version 0
/// has no `v` field.
pub fn is_environment(v: &Value) -> bool {
    if v.is_object() {
        return is_env_object(v);
    }
    v.as_array()
        .and_then(|a| a.first())
        .is_some_and(is_env_object)
}

fn is_env_object(v: &Value) -> bool {
    match v.get("v") {
        Some(Value::Number(_)) | None => {}
        Some(_) => return false,
    }
    v.get("name").and_then(Value::as_str).is_some()
        && v.get("requests").is_none()
        && v.get("folders").is_none()
        && (v.get("variables").and_then(Value::as_array).is_some()
            || v.get("variables").and_then(Value::as_object).is_some())
}

/// Imports a Hoppscotch collection export: one collection or a list of them.
pub fn import_collection(v: &Value) -> Result<ImportResult, String> {
    let mut r = ImportResult::default();
    let mut ctx = Ctx {
        skipped: Vec::new(),
    };
    match v.as_array().map(Vec::as_slice) {
        // Hoppscotch exports one collection as a one-element array.
        Some([one]) => {
            let auth = auth(one.get("auth"), "(collection)", &mut ctx).unwrap_or_default();
            r.root = folder(one, "", auth, true, &mut ctx);
            r.variables = collection_variables(one);
        }
        Some(list) => {
            r.root.name = "Hoppscotch".into();
            for c in list {
                let auth = auth(c.get("auth"), "(collection)", &mut ctx).unwrap_or_default();
                r.root.folders.push(folder(c, "", auth, false, &mut ctx));
            }
        }
        None => {
            let auth = auth(v.get("auth"), "(collection)", &mut ctx).unwrap_or_default();
            r.root = folder(v, "", auth, true, &mut ctx);
            r.variables = collection_variables(v);
        }
    }
    ctx.dedup();
    if r.root.count_requests() == 0 {
        return Err("no Hoppscotch requests in the collection".into());
    }
    r.skipped = ctx.skipped;
    Ok(r)
}

/// The variables of one environment file.
fn env_variables(e: &Value, item: &str, ctx: &mut Ctx) -> Vec<(String, String)> {
    let mut out = Vec::new();
    match e.get("variables") {
        Some(Value::Array(vars)) => {
            for var in vars {
                let key = get_str(var, "key");
                if key.is_empty() {
                    continue;
                }
                let current = get_str(var, "currentValue");
                let initial = get_str(var, "initialValue");
                let value = if !current.is_empty() {
                    current
                } else if !initial.is_empty() {
                    initial
                } else {
                    get_str(var, "value")
                };
                if value.is_empty() && var.get("secret").and_then(Value::as_bool) == Some(true) {
                    // A secret variable is exported without its value.
                    ctx.skip(
                        item,
                        format!("secret variable \"{key}\" has no value in the export"),
                    );
                    continue;
                }
                out.push((key, value));
            }
        }
        Some(Value::Object(map)) => {
            for (key, value) in map {
                let value = match value {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                out.push((key.clone(), value));
            }
        }
        _ => {}
    }
    out
}

/// Imports a Hoppscotch environment export: one environment or a list.
pub fn import_environment(v: &Value) -> Result<ImportResult, String> {
    let list: Vec<&Value> = match v {
        Value::Array(a) => a.iter().collect(),
        other => vec![other],
    };
    let mut ctx = Ctx {
        skipped: Vec::new(),
    };
    let mut envs = Vec::new();
    for e in list {
        let name = get_str(e, "name");
        if name.is_empty() {
            continue;
        }
        let variables = env_variables(e, &name, &mut ctx);
        envs.push(ImportEnvironment { name, variables });
    }
    if envs.is_empty() {
        return Err("no Hoppscotch environment in the file".into());
    }
    Ok(ImportResult {
        environments: envs,
        skipped: ctx.skipped,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "v": 12,
        "name": "Sample API",
        "description": "A sample collection",
        "auth": { "authType": "bearer", "token": "<<token>>", "authActive": true },
        "variables": [
            { "key": "base_url", "initialValue": "http://localhost", "currentValue": "http://localhost:3000", "secret": false }
        ],
        "folders": [
            {
                "v": 12,
                "name": "Users",
                "folders": [
                    { "v": 12, "name": "Admin", "folders": [], "requests": [] }
                ],
                "requests": [
                    {
                        "v": "17",
                        "name": "List users",
                        "method": "get",
                        "endpoint": "<<base_url>>/users",
                        "params": [
                            { "key": "page", "value": "1", "active": true },
                            { "key": "draft", "value": "1", "active": false }
                        ],
                        "headers": [
                            { "key": "Accept", "value": "application/json", "active": true }
                        ],
                        "auth": { "authType": "inherit", "authActive": true },
                        "body": { "contentType": null, "body": null }
                    },
                    {
                        "v": "17",
                        "name": "Create user",
                        "method": "POST",
                        "endpoint": "<<base_url>>/users",
                        "params": [],
                        "headers": [],
                        "auth": { "authType": "none", "authActive": true },
                        "body": { "contentType": "application/json", "body": "{\"name\": \"<<name>>\"}" },
                        "preRequestScript": "",
                        "testScript": "pw.expect(1).toBe(1)",
                        "requestVariables": [{ "key": "name", "value": "Ada" }],
                        "responses": {
                            "res1": {
                                "name": "One user",
                                "originalRequest": {},
                                "status": "OK",
                                "code": 200,
                                "headers": [{ "key": "Content-Type", "value": "application/json" }],
                                "body": "{\"id\": 7}"
                            }
                        }
                    },
                    {
                        "v": "17",
                        "name": "Login",
                        "method": "POST",
                        "endpoint": "<<base_url>>/login",
                        "params": [],
                        "headers": [],
                        "auth": { "authType": "api-key", "key": "X-Key", "value": "k", "addTo": "QUERY_PARAMS", "authActive": true },
                        "body": { "contentType": "application/x-www-form-urlencoded", "body": "user=ada&pass=s3cret" }
                    },
                    {
                        "v": "17",
                        "name": "Upload",
                        "method": "POST",
                        "endpoint": "<<base_url>>/upload",
                        "params": [],
                        "headers": [],
                        "auth": { "authType": "none", "authActive": true },
                        "body": { "contentType": "multipart/form-data", "body": [
                            { "key": "note", "isFile": false, "value": "hello", "active": true },
                            { "key": "file", "isFile": true, "value": null, "active": true }
                        ] }
                    }
                ]
            }
        ],
        "requests": [
            {
                "v": "17",
                "name": "Basic",
                "method": "GET",
                "endpoint": "<<base_url>>/basic",
                "params": [],
                "headers": [],
                "auth": { "authType": "basic", "username": "ada", "password": "s3cret", "authActive": true },
                "body": { "contentType": null, "body": null }
            }
        ]
    }"#;

    const ENV: &str = r#"{
        "v": 2,
        "name": "dev",
        "variables": [
            { "key": "base_url", "initialValue": "http://localhost:3000", "currentValue": "", "secret": false },
            { "key": "token", "initialValue": "", "currentValue": "", "secret": true }
        ]
    }"#;

    const ENV_V0: &str = r#"{ "name": "legacy", "variables": [{ "key": "a", "value": "1" }] }"#;

    const ENV_MAP: &str = r#"{ "v": 2, "name": "map", "variables": { "a": "1", "b": "2" } }"#;

    #[test]
    fn detects_hoppscotch_and_not_others() {
        let c: Value = serde_json::from_str(SAMPLE).unwrap();
        assert!(is_collection(&c));
        assert!(is_collection(&serde_json::Value::Array(vec![c.clone()])));
        assert!(!is_collection(&serde_json::json!({
            "info": { "name": "P", "schema": "v2.1.0" }, "item": []
        })));
        let e: Value = serde_json::from_str(ENV).unwrap();
        assert!(is_environment(&e));
        assert!(is_environment(
            &serde_json::from_str::<Value>(ENV_V0).unwrap()
        ));
        assert!(!is_environment(&c));
    }

    #[test]
    fn imports_the_collection() {
        let c: Value = serde_json::from_str(SAMPLE).unwrap();
        let r = import_collection(&c).unwrap();
        assert_eq!(r.root.name, "Sample API");
        assert_eq!(r.root.settings.description, "A sample collection");
        assert_eq!(
            r.variables,
            vec![("base_url".into(), "http://localhost:3000".into())]
        );
        let users = &r.root.folders[0];
        assert_eq!(users.requests.len(), 4);
        assert_eq!(users.folders[0].name, "Admin");
        assert_eq!(r.root.requests.len(), 1);

        let list = &users.requests[0].1;
        let Request::Http(h) = list else {
            panic!("expected http")
        };
        assert_eq!(h.method, "GET");
        assert_eq!(h.url, "{{base_url}}/users");
        assert_eq!(h.params[1].name, "draft");
        assert!(!h.params[1].enabled);
        assert!(matches!(h.auth, Auth::Inherit));
        assert!(h.common.description.is_empty());

        let create = &users.requests[1].1;
        let Request::Http(h) = create else {
            panic!("expected http")
        };
        assert_eq!(
            h.body,
            Body::Json {
                text: "{\"name\": \"{{name}}\"}".into()
            }
        );
        let reasons: Vec<&str> = r.skipped.iter().map(|s| s.reason.as_str()).collect();
        assert!(reasons.iter().any(|s| s.contains("templates became")));
        assert!(
            reasons
                .iter()
                .any(|s| s.contains("scripts were not imported"))
        );
        assert!(
            reasons
                .iter()
                .any(|s| s.contains("request variable \"name\""))
        );

        let ex = users.examples.get(&1).unwrap();
        assert_eq!(ex.len(), 1);
        assert_eq!(ex[0].name, "One user");
        assert_eq!(ex[0].status, 200);
        assert_eq!(
            ex[0].headers,
            vec![("Content-Type".into(), "application/json".into())]
        );
        assert_eq!(ex[0].body, b"{\"id\": 7}");

        let login = &users.requests[2].1;
        let Request::Http(h) = login else {
            panic!("expected http")
        };
        assert!(matches!(
            h.auth,
            Auth::ApiKey {
                location: ApiKeyLocation::Query,
                ..
            }
        ));
        assert_eq!(
            h.body,
            Body::Raw {
                content_type: "application/x-www-form-urlencoded".into(),
                text: "user=ada&pass=s3cret".into()
            }
        );
        assert!(reasons.iter().any(|s| s.contains("kept as raw text")));

        let upload = &users.requests[3].1;
        let Request::Http(h) = upload else {
            panic!("expected http")
        };
        let Body::Multipart { parts } = &h.body else {
            panic!("expected multipart")
        };
        assert_eq!(parts[0].name, "note");
        assert!(matches!(&parts[0].kind, PartKind::Text { value } if value == "hello"));
        assert!(matches!(&parts[1].kind, PartKind::File { path, .. } if path.is_empty()));
        assert!(reasons.iter().any(|s| s.contains("file part \"file\"")));

        let basic = &r.root.requests[0].1;
        let Request::Http(h) = basic else {
            panic!("expected http")
        };
        assert!(matches!(h.auth, Auth::Basic { ref username, .. } if username == "ada"));

        // One skip per (item, reason): the template note appears once per
        // templated request, even when several fields carry templates.
        let templated: Vec<String> = r
            .skipped
            .iter()
            .filter(|s| s.reason.contains("templates became"))
            .map(|s| s.item.clone())
            .collect();
        assert_eq!(
            templated,
            [
                "(collection)",
                "Users / List users",
                "Users / Create user",
                "Users / Login",
                "Users / Upload",
                "Basic"
            ]
        );
    }

    #[test]
    fn imports_a_collection_list() {
        let c: Value = serde_json::from_str(SAMPLE).unwrap();
        let r = import_collection(&Value::Array(vec![c.clone(), c])).unwrap();
        assert_eq!(r.root.name, "Hoppscotch");
        assert_eq!(r.root.folders.len(), 2);
        assert!(r.variables.is_empty());
        assert!(
            r.skipped
                .iter()
                .any(|s| s.reason.contains("collection variables were not imported"))
        );
    }

    #[test]
    fn imports_environments() {
        let e: Value = serde_json::from_str(ENV).unwrap();
        let r = import_environment(&e).unwrap();
        assert_eq!(r.environments.len(), 1);
        assert_eq!(r.environments[0].name, "dev");
        assert_eq!(
            r.environments[0].variables,
            vec![("base_url".into(), "http://localhost:3000".into())]
        );
        assert!(
            r.skipped
                .iter()
                .any(|s| s.reason.contains("secret variable \"token\" has no value"))
        );

        let r = import_environment(&serde_json::from_str::<Value>(ENV_V0).unwrap()).unwrap();
        assert_eq!(r.environments[0].variables, vec![("a".into(), "1".into())]);

        let r = import_environment(&serde_json::from_str::<Value>(ENV_MAP).unwrap()).unwrap();
        assert_eq!(
            r.environments[0].variables,
            vec![("a".into(), "1".into()), ("b".into(), "2".into())]
        );

        let both: Value = serde_json::from_str(&format!("[{ENV}, {ENV_V0}]")).unwrap();
        let r = import_environment(&both).unwrap();
        assert_eq!(r.environments.len(), 2);
    }

    #[test]
    fn errors_on_an_empty_collection() {
        let c = serde_json::json!({ "v": 12, "name": "Empty", "folders": [], "requests": [] });
        assert!(import_collection(&c).is_err());
    }
}
