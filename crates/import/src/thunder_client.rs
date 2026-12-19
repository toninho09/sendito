//! A Thunder Client collection: the `.vscode/thunder-tests/thunderCollection.json`
//! file and the exported document. The file is an array of items; the export is
//! an object with `client: "Thunder Client"`.

use sendito_core::model::{
    ApiKeyLocation, Auth, Body, FolderSettings, HttpOptions, HttpRequest, KeyValue, MultipartPart,
    PartKind, Request, RequestCommon,
};
use serde_json::Value;
use std::path::Path;

use crate::{ImportEnvironment, ImportFolder, ImportResult, Skipped};

/// The marker of an exported Thunder Client document.
pub fn is_thunder_client(value: &Value) -> bool {
    value.get("client").and_then(Value::as_str) == Some("Thunder Client")
}

/// Imports a Thunder Client collection: the `thunderCollection.json` array or
/// an exported document object.
pub fn import(text: &str) -> Result<ImportResult, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    import_value(&value)
}

/// Imports an already parsed Thunder Client collection.
pub fn import_value(value: &Value) -> Result<ImportResult, String> {
    let mut r = ImportResult::default();
    match value {
        Value::Array(items) => import_items(items, &mut r),
        Value::Object(_) => import_document(value, &mut r),
        _ => return Err("a Thunder Client collection is an array or an object".into()),
    }
    let empty = r.root.name.is_empty()
        && r.root.folders.is_empty()
        && r.root.requests.is_empty()
        && r.skipped.is_empty();
    if empty {
        return Err("no Thunder Client items in the collection".into());
    }
    if r.root.name.is_empty() {
        r.root.name = "Thunder Client".into();
    }
    Ok(r)
}

/// Reads the `thunderEnvironment.json` file that sits next to the collection.
/// A missing file imports no environment.
pub fn environments(path: &Path, result: &mut ImportResult) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        result.skipped.push(Skipped {
            item: path.display().to_string(),
            reason: "the environment file is not valid JSON".into(),
        });
        return;
    };
    let mut defaults: Vec<String> = Vec::new();
    let mut envs: Vec<ImportEnvironment> = Vec::new();
    for item in value.as_array().into_iter().flatten() {
        let Some(name) = string_at(item, &["name"]) else {
            continue;
        };
        if item.get("default").and_then(Value::as_bool) == Some(true) {
            defaults.push(name.clone());
        }
        envs.push(ImportEnvironment {
            name,
            variables: vars_of(item),
        });
    }
    // The default environment comes first; the rest keep their order.
    envs.sort_by_key(|e| !defaults.contains(&e.name));
    result.environments.extend(envs);
}

fn vars_of(item: &Value) -> Vec<(String, String)> {
    let mut vars = Vec::new();
    let Some(v) = item.get("vals").or_else(|| item.get("data")) else {
        return vars;
    };
    match v {
        Value::Array(pairs) => {
            for p in pairs {
                let key = string_at(p, &["key"]).or_else(|| string_at(p, &["name"]));
                if let Some(key) = key {
                    vars.push((key, string_at(p, &["value"]).unwrap_or_default()));
                }
            }
        }
        Value::Object(map) => {
            for (key, value) in map {
                let value = match value {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                vars.push((key.clone(), value));
            }
        }
        _ => {}
    }
    vars
}

// --- Shared mapping -------------------------------------------------------

/// A folder found in the collection.
struct TcFolder {
    id: String,
    parent: String,
    name: String,
    description: Option<String>,
}

/// A request found in the collection.
struct TcRequest {
    parent: String,
    name: String,
    request: HttpRequest,
}

struct Ctx {
    skipped: Vec<Skipped>,
}

impl Ctx {
    fn skip(&mut self, item: &str, reason: impl Into<String>) {
        self.skipped.push(Skipped {
            item: item.into(),
            reason: reason.into(),
        });
    }
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        _ => String::new(),
    }
}

fn string_at(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| v.get(*k).map(s))
        .filter(|s| !s.is_empty())
}

/// `isDisabled` in the export, `enabled: false` in the file.
fn is_disabled(v: &Value) -> bool {
    if let Some(d) = v.get("isDisabled").and_then(Value::as_bool) {
        return d;
    }
    v.get("enabled").and_then(Value::as_bool) == Some(false)
}

fn kv_list(v: &Value) -> Vec<KeyValue> {
    v.as_array()
        .map(|list| {
            list.iter()
                .map(|entry| {
                    let key = string_at(entry, &["name"]).unwrap_or_default();
                    let mut kv =
                        KeyValue::new(key, string_at(entry, &["value"]).unwrap_or_default());
                    kv.enabled = !is_disabled(entry);
                    kv
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `docs` is a string in the file, `{content}` in the export.
fn description(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(_) => string_at(v, &["content"]).unwrap_or_default(),
        _ => String::new(),
    }
}

fn auth_of(v: Option<&Value>, item: &str, ctx: &mut Ctx) -> Auth {
    let Some(v) = v else {
        return Auth::Inherit;
    };
    let kind = string_at(v, &["type"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    match kind.as_str() {
        "" | "inherit" => Auth::Inherit,
        "none" => Auth::None,
        "basic" => Auth::Basic {
            username: string_at(v, &["username"]).unwrap_or_default(),
            password: string_at(v, &["password"]).unwrap_or_default(),
        },
        "bearer" => Auth::Bearer {
            token: string_at(v, &["token"]).unwrap_or_default(),
        },
        "apikey" => Auth::ApiKey {
            key: string_at(v, &["key"]).unwrap_or_default(),
            value: string_at(v, &["value"]).unwrap_or_default(),
            location: match string_at(v, &["placement"])
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str()
            {
                "query" => ApiKeyLocation::Query,
                _ => ApiKeyLocation::Header,
            },
        },
        other => {
            ctx.skip(
                item,
                format!("its \"{other}\" auth is not supported, so the request has no auth"),
            );
            Auth::None
        }
    }
}

fn body_of(v: Option<&Value>, item: &str, ctx: &mut Ctx) -> Body {
    let Some(v) = v else {
        return Body::None;
    };
    let kind = string_at(v, &["type"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    match kind.as_str() {
        "" | "none" => Body::None,
        "json" => Body::Json {
            text: string_at(v, &["raw"]).unwrap_or_default(),
        },
        "text" => Body::Raw {
            content_type: "text/plain".into(),
            text: string_at(v, &["raw"]).unwrap_or_default(),
        },
        "xml" => Body::Raw {
            content_type: "application/xml".into(),
            text: string_at(v, &["raw"]).unwrap_or_default(),
        },
        "formencoded" | "form" => Body::Form {
            fields: v.get("form").map(kv_list).unwrap_or_default(),
        },
        "formdata" | "multipart" => Body::Multipart {
            parts: v
                .get("form")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .map(|p| MultipartPart {
                            name: string_at(p, &["name"]).unwrap_or_default(),
                            kind: PartKind::Text {
                                value: string_at(p, &["value"]).unwrap_or_default(),
                            },
                            content_type: String::new(),
                            enabled: !is_disabled(p),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        "graphql" => {
            let g = v.get("graphql").cloned().unwrap_or(Value::Null);
            Body::GraphQL {
                query: string_at(&g, &["query"]).unwrap_or_default(),
                variables: g
                    .get("variables")
                    .cloned()
                    .unwrap_or(Value::Null)
                    .to_string(),
                operation_name: string_at(&g, &["operationName"]).unwrap_or_default(),
            }
        }
        "binary" => {
            ctx.skip(item, "its binary body was not imported");
            Body::None
        }
        other => {
            ctx.skip(item, format!("its \"{other}\" body is not supported"));
            Body::None
        }
    }
}

fn options_of(v: Option<&Value>) -> HttpOptions {
    let mut o = HttpOptions::default();
    let Some(v) = v else {
        return o;
    };
    if let Some(f) = v.get("followRedirects").and_then(Value::as_bool) {
        o.follow_redirects = f;
    }
    if let Some(t) = v.get("timeout").and_then(Value::as_u64) {
        o.timeout_ms = Some(t);
    }
    if let Some(b) = v.get("verifyCertificate").and_then(Value::as_bool) {
        o.verify_tls = b;
    }
    o
}

/// Folds the flat folder and request lists into the folder tree. Requests
/// whose parent is unknown go to the root.
fn assemble(folders: Vec<TcFolder>, requests: Vec<TcRequest>, r: &mut ImportResult) {
    let ids: Vec<String> = folders.iter().map(|f| f.id.clone()).collect();
    let mut unmatched = Vec::new();
    let mut matched = Vec::new();
    for req in requests {
        if req.parent.is_empty() || !ids.contains(&req.parent) {
            unmatched.push(req);
        } else {
            matched.push(req);
        }
    }
    r.root.folders = build_tree(&folders, &matched, "");
    r.root.requests.extend(
        unmatched
            .into_iter()
            .map(|t| (t.name, Request::Http(t.request))),
    );
}

/// Builds the subtree of `parent`: its folders first, then its requests.
fn build_tree(folders: &[TcFolder], requests: &[TcRequest], parent: &str) -> Vec<ImportFolder> {
    let mut out = Vec::new();
    for f in folders.iter().filter(|f| f.parent == parent) {
        let mut folder = ImportFolder {
            name: f.name.clone(),
            settings: FolderSettings {
                description: f.description.clone().unwrap_or_default(),
                ..Default::default()
            },
            folders: build_tree(folders, requests, &f.id),
            requests: requests
                .iter()
                .filter(|t| t.parent == f.id)
                .map(|t| (t.name.clone(), Request::Http(t.request.clone())))
                .collect(),
            examples: Default::default(),
        };
        if folder.name.is_empty() {
            folder.name = "Folder".into();
        }
        out.push(folder);
    }
    out
}

fn request_of(it: &Value, item: &str, ctx: &mut Ctx) -> HttpRequest {
    let method = {
        let m = string_at(it, &["method"]).unwrap_or_else(|| "GET".into());
        m.to_ascii_uppercase()
    };
    let description = it
        .get("docs")
        .or_else(|| it.get("description"))
        .map(description)
        .unwrap_or_default();
    HttpRequest {
        method,
        url: string_at(it, &["url"]).unwrap_or_default(),
        params: it.get("params").map(kv_list).unwrap_or_default(),
        headers: it.get("headers").map(kv_list).unwrap_or_default(),
        body: body_of(it.get("body"), item, ctx),
        auth: auth_of(it.get("auth"), item, ctx),
        options: options_of(it.get("settings")),
        origin: None,
        common: RequestCommon {
            description,
            ..Default::default()
        },
    }
}

fn label(folders: &[TcFolder], parent: &str, name: &str) -> String {
    match folders.iter().find(|f| f.id == parent) {
        Some(f) => format!("{} / {name}", f.name),
        None => name.to_string(),
    }
}

fn script_reason() -> String {
    "its pre-request script was not imported (Sendito runs no JavaScript; rebuild checks in the Scripts tab)".into()
}

fn tests_reason() -> String {
    "its scriptless tests were not imported (rebuild them as assertions in the Scripts tab)".into()
}

// --- The on-disk file: an array of items ----------------------------------

/// True when the item is a folder, not a request.
fn is_folder(it: &Value) -> bool {
    string_at(it, &["method"]).is_none() && it.get("containers").is_some()
}

fn import_items(items: &[Value], r: &mut ImportResult) {
    let mut ctx = Ctx { skipped: vec![] };
    // The collection name comes from the first item with a `colName`.
    for it in items {
        if let (Some(name), true) = (string_at(it, &["colName"]), r.root.name.is_empty()) {
            r.root.name = name;
        }
    }
    // Folders first, so that skip labels can name the parent folder.
    let mut folders = Vec::new();
    for it in items {
        if !is_folder(it) {
            continue;
        }
        folders.push(TcFolder {
            id: string_at(it, &["_id"]).unwrap_or_default(),
            parent: string_at(it, &["containerId"])
                .or_else(|| string_at(it, &["folderId"]))
                .unwrap_or_default(),
            name: string_at(it, &["name"]).unwrap_or_default(),
            description: it.get("docs").map(description).filter(|d| !d.is_empty()),
        });
    }
    let mut requests = Vec::new();
    for it in items {
        if string_at(it, &["url"]).is_none() || is_folder(it) {
            continue;
        }
        let name = string_at(it, &["name"]).unwrap_or_default();
        let parent = string_at(it, &["containerId"])
            .or_else(|| string_at(it, &["folderId"]))
            .unwrap_or_default();
        let item = label(&folders, &parent, &name);
        if string_at(it, &["preReq"]).is_some() {
            ctx.skip(&item, script_reason());
        }
        if it
            .get("tests")
            .and_then(Value::as_array)
            .is_some_and(|t| !t.is_empty())
        {
            ctx.skip(&item, tests_reason());
        }
        requests.push(TcRequest {
            parent,
            name,
            request: request_of(it, &item, &mut ctx),
        });
    }
    assemble(folders, requests, r);
    r.skipped.extend(ctx.skipped);
}

// --- The exported document ------------------------------------------------

fn import_document(doc: &Value, r: &mut ImportResult) {
    let mut ctx = Ctx { skipped: vec![] };
    if let Some(name) = string_at(doc, &["name"]) {
        r.root.name = name;
    }
    r.root.settings.description = doc.get("description").map(description).unwrap_or_default();
    let mut folders = Vec::new();
    for f in doc
        .get("folders")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        folders.push(TcFolder {
            id: string_at(f, &["_id"]).unwrap_or_default(),
            parent: string_at(f, &["containerId"]).unwrap_or_default(),
            name: string_at(f, &["name"]).unwrap_or_default(),
            description: f
                .get("description")
                .map(description)
                .filter(|d| !d.is_empty()),
        });
    }
    let mut requests = Vec::new();
    for it in doc
        .get("requests")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = string_at(it, &["name"]).unwrap_or_default();
        let parent = string_at(it, &["containerId"]).unwrap_or_default();
        let item = label(&folders, &parent, &name);
        if it
            .get("preScripts")
            .and_then(Value::as_array)
            .is_some_and(|p| !p.is_empty())
        {
            ctx.skip(&item, script_reason());
        }
        if it
            .get("tests")
            .and_then(Value::as_array)
            .is_some_and(|t| !t.is_empty())
        {
            ctx.skip(&item, tests_reason());
        }
        requests.push(TcRequest {
            parent,
            name,
            request: request_of(it, &item, &mut ctx),
        });
    }
    assemble(folders, requests, r);
    r.skipped.extend(ctx.skipped);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sendito_core::model::Body;

    /// The on-disk file: one folder, the request kinds the task lists.
    const FILE_SAMPLE: &str = r#"[
      {"_id": "c1", "colName": "Demo"},
      {"_id": "f1", "name": "Users", "containers": [], "docs": "User endpoints"},
      {"_id": "r1", "containerId": "f1", "name": "List users",
       "url": "{{base}}/users", "method": "GET",
       "headers": [{"name": "Accept", "value": "application/json", "enabled": true},
                    {"name": "X-Debug", "value": "1", "enabled": false}],
       "params": [{"name": "page", "value": "1", "enabled": true}],
       "docs": "Lists the users"},
      {"_id": "r2", "containerId": "f1", "name": "Create user",
       "url": "{{base}}/users", "method": "POST",
       "body": {"type": "json", "raw": "{\"name\": \"Ada\"}"}},
      {"_id": "r3", "name": "Upload", "url": "{{base}}/upload", "method": "POST",
       "body": {"type": "formdata",
                 "form": [{"name": "note", "value": "hi", "enabled": true}]}},
      {"_id": "r4", "name": "Login", "url": "{{base}}/login", "method": "POST",
       "auth": {"type": "basic", "username": "ada", "password": "s3cret"},
       "preReq": "console.log('hi')",
       "tests": [{"type": "status", "action": "equals", "value": 200}]},
      {"_id": "r5", "name": "Search", "url": "{{base}}/search", "method": "GET",
       "auth": {"type": "apikey", "key": "X-Key", "value": "k1", "placement": "query"}}
    ]"#;

    /// The exported document: nested folders, `isDisabled`, settings.
    const EXPORT_SAMPLE: &str = r#"{
      "client": "Thunder Client",
      "name": "Exported",
      "description": "A demo export",
      "folders": [
        {"_id": "f1", "name": "Users"},
        {"_id": "f2", "name": "Admin", "containerId": "f1"}
      ],
      "requests": [
        {"_id": "r1", "colId": "c1", "containerId": "f2", "name": "List",
         "url": "{{base}}/users", "method": "GET",
         "headers": [{"name": "X-Debug", "value": "1", "isDisabled": true}],
         "settings": {"followRedirects": false, "timeout": 2500, "verifyCertificate": false},
         "preScripts": ["await 1"]},
        {"_id": "r2", "colId": "c1", "name": "Ping",
         "url": "{{base}}/ping", "method": "GET",
         "body": {"type": "graphql", "graphql": {"query": "{ ping }"}},
         "auth": {"type": "oauth2", "accessToken": "t"},
         "tests": [{"type": "status", "action": "equals", "value": 200}]}
      ]
    }"#;

    #[test]
    fn imports_the_file_format() {
        let r = import(FILE_SAMPLE).unwrap();
        assert_eq!(r.root.name, "Demo");
        assert_eq!(r.root.count_requests(), 5);
        let users = &r.root.folders[0];
        assert_eq!(users.name, "Users");
        assert_eq!(users.settings.description, "User endpoints");
        let Request::Http(list) = &users.requests[0].1 else {
            panic!("expected http")
        };
        assert_eq!(list.common.description, "Lists the users");
        assert_eq!(list.url, "{{base}}/users");
        assert!(list.headers[0].enabled);
        assert!(!list.headers[1].enabled);
        let Request::Http(create) = &users.requests[1].1 else {
            panic!("expected http")
        };
        assert_eq!(
            create.body,
            Body::Json {
                text: "{\"name\": \"Ada\"}".into()
            }
        );
        let Request::Http(upload) = &r.root.requests[0].1 else {
            panic!("expected http")
        };
        assert_eq!(
            upload.body,
            Body::Multipart {
                parts: vec![MultipartPart {
                    name: "note".into(),
                    kind: PartKind::Text { value: "hi".into() },
                    content_type: String::new(),
                    enabled: true,
                }]
            }
        );
        let Request::Http(login) = &r.root.requests[1].1 else {
            panic!("expected http")
        };
        assert_eq!(
            login.auth,
            Auth::Basic {
                username: "ada".into(),
                password: "s3cret".into()
            }
        );
        assert_eq!(r.skipped.len(), 2, "{:?}", r.skipped);
        assert!(r.skipped[0].reason.contains("pre-request script"));
        assert!(r.skipped[1].reason.contains("scriptless tests"));
        let Request::Http(search) = &r.root.requests[2].1 else {
            panic!("expected http")
        };
        assert_eq!(
            search.auth,
            Auth::ApiKey {
                key: "X-Key".into(),
                value: "k1".into(),
                location: ApiKeyLocation::Query,
            }
        );
    }

    #[test]
    fn imports_the_exported_document() {
        let r = import(EXPORT_SAMPLE).unwrap();
        assert_eq!(r.root.name, "Exported");
        assert_eq!(r.root.settings.description, "A demo export");
        assert_eq!(r.root.count_requests(), 2);
        let admin = &r.root.folders[0].folders[0];
        assert_eq!(admin.name, "Admin");
        let Request::Http(list) = &admin.requests[0].1 else {
            panic!("expected http")
        };
        assert!(!list.headers[0].enabled);
        assert!(!list.options.follow_redirects);
        assert_eq!(list.options.timeout_ms, Some(2500));
        assert!(!list.options.verify_tls);
        let Request::Http(ping) = &r.root.requests[0].1 else {
            panic!("expected http")
        };
        assert_eq!(
            ping.body,
            Body::GraphQL {
                query: "{ ping }".into(),
                variables: "null".into(),
                operation_name: String::new(),
            }
        );
        assert_eq!(r.skipped.len(), 3, "{:?}", r.skipped);
    }

    #[test]
    fn imports_environments_with_the_default_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("thunderEnvironment.json");
        std::fs::write(
            &path,
            r#"[{"name": "stage", "vals": [{"key": "base", "value": "https://stage"}]},
                {"name": "dev", "default": true, "vals": [{"key": "base", "value": "http://localhost"}]}]"#,
        )
        .unwrap();
        let mut r = ImportResult::default();
        environments(&path, &mut r);
        assert_eq!(r.environments.len(), 2);
        assert_eq!(r.environments[0].name, "dev");
        assert_eq!(
            r.environments[0].variables,
            vec![("base".to_string(), "http://localhost".to_string())]
        );
    }

    #[test]
    fn rejects_a_postman_collection() {
        assert!(import("[{\"info\": {}}]").is_err());
    }
}
