//! A Yaak workspace: a directory of synced `*.yaml` files (one resource per
//! file) or the exported JSON document (one array per resource kind). See the
//! `yaak-sync` crate and the export dialog of
//! <https://github.com/mountain-loop/yaak>.

use sendito_core::model::{
    ApiKeyLocation, Auth, Body, HttpOptions, HttpRequest, KeyValue, MultipartPart, PartKind,
    RequestCommon,
};
use serde_json::Value;
use std::cmp::Ordering;
use std::fs;
use std::path::Path;

use crate::{
    Ctx, FolderNode, ImportEnvironment, ImportResult, RequestNode, assemble, is_disabled, kv_list,
    label, string_at,
};

/// The `model` values a synced file or an exported entry can hold.
const MODELS: [&str; 6] = [
    "workspace",
    "environment",
    "folder",
    "http_request",
    "grpc_request",
    "websocket_request",
];

/// True when the directory holds synced Yaak files: a direct `*.yaml` or
/// `*.yml` file whose content declares a known `model`.
pub fn is_yaak_dir(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    let mut files: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    files.sort();
    files.iter().any(|p| {
        matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("yaml") | Some("yml")
        ) && fs::read_to_string(p)
            .ok()
            .and_then(|t| serde_norway::from_str::<Value>(&t).ok())
            .and_then(|v| model_of(&v))
            .is_some()
    })
}

/// True when the document holds Yaak resource arrays.
pub fn is_yaak_export(value: &Value) -> bool {
    value
        .get("httpRequests")
        .and_then(Value::as_array)
        .is_some()
        || value.get("workspaces").and_then(Value::as_array).is_some()
}

/// Imports the synced files of the directory.
pub fn import_dir(path: &Path) -> Result<ImportResult, String> {
    let entries = fs::read_dir(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut files: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    files.sort();
    let mut models = Vec::new();
    let mut ctx = Ctx {
        skipped: Vec::new(),
    };
    for p in files {
        if !matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("yaml") | Some("yml")
        ) {
            continue;
        }
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let text = fs::read_to_string(&p).map_err(|e| format!("cannot read {name}: {e}"))?;
        let v: Value =
            serde_norway::from_str(&text).map_err(|e| format!("{name} is not valid YAML: {e}"))?;
        match model_of(&v) {
            Some(_) => models.push(v),
            None => ctx.skip(name, "its model is not one Sendito imports"),
        }
    }
    let mut r = ImportResult::default();
    import_models(models, &mut r, &mut ctx)?;
    Ok(r)
}

/// Imports the exported JSON document.
pub fn import_export(text: &str) -> Result<ImportResult, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let mut models = Vec::new();
    // The array key names the kind; the entries carry no `model` field, so
    // the importer tags each entry with one.
    for (key, model) in [
        ("workspaces", "workspace"),
        ("environments", "environment"),
        ("folders", "folder"),
        ("httpRequests", "http_request"),
        ("grpcRequests", "grpc_request"),
        ("websocketRequests", "websocket_request"),
    ] {
        if let Some(list) = v.get(key).and_then(Value::as_array) {
            for mut entry in list.iter().cloned() {
                if let Value::Object(ref mut o) = entry {
                    o.insert("model".into(), Value::String(model.into()));
                }
                models.push(entry);
            }
        }
    }
    let mut r = ImportResult::default();
    let mut ctx = Ctx {
        skipped: Vec::new(),
    };
    import_models(models, &mut r, &mut ctx)?;
    Ok(r)
}

/// The `model` value when it names a resource the importer knows.
fn model_of(v: &Value) -> Option<String> {
    string_at(v, &["model"]).filter(|m| MODELS.contains(&m.as_str()))
}

/// The first non-null value among the keys. The synced files hold the
/// snake_case keys of the Rust structs; the export holds camelCase keys.
fn field<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| v.get(*k)).filter(|v| !v.is_null())
}

/// The `sort_priority`, `0.0` when absent.
fn sort_of(v: &Value) -> f64 {
    field(v, &["sort_priority", "sortPriority"])
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

/// Maps the resources to folders, requests and environments, then builds the
/// tree. Folders and requests keep their `sort_priority` order. Folders come
/// first, so that skip labels can name the parent folder.
fn import_models(models: Vec<Value>, r: &mut ImportResult, ctx: &mut Ctx) -> Result<(), String> {
    let mut folders: Vec<(f64, FolderNode)> = Vec::new();
    let mut later = Vec::new();
    for v in models {
        let m = model_of(&v).unwrap_or_default();
        match m.as_str() {
            "workspace" => workspace_of(&v, r),
            "environment" => environment_of(&v, r),
            "folder" => folders.push((sort_of(&v), folder_of(&v, ctx))),
            _ => later.push(v),
        }
    }
    folders.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    let folders: Vec<FolderNode> = folders.into_iter().map(|(_, f)| f).collect();

    let mut requests: Vec<(f64, RequestNode)> = Vec::new();
    for v in later {
        let m = model_of(&v).unwrap_or_default();
        let name = string_at(&v, &["name"]).unwrap_or_else(|| "Request".into());
        match m.as_str() {
            "http_request" => {
                let item = label(&folders, &parent_of(&v), &name);
                requests.push((sort_of(&v), request_of(&v, &item, ctx)));
            }
            "grpc_request" | "websocket_request" => {
                let item = label(&folders, &parent_of(&v), &name);
                ctx.skip(&item, "it is not an HTTP request");
            }
            _ => {}
        }
    }
    requests.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    let requests: Vec<RequestNode> = requests.into_iter().map(|(_, t)| t).collect();

    assemble(folders, requests, r);
    r.skipped.append(&mut ctx.skipped);
    if r.root.name.is_empty() {
        r.root.name = "Yaak Workspace".into();
    }
    if r.root.folders.is_empty()
        && r.root.requests.is_empty()
        && r.environments.is_empty()
        && r.variables.is_empty()
    {
        return Err("no Yaak requests found".into());
    }
    Ok(())
}

/// The workspace name and description become the collection root.
fn workspace_of(v: &Value, r: &mut ImportResult) {
    if r.root.name.is_empty() {
        r.root.name = string_at(v, &["name"]).unwrap_or_default();
    }
    if r.root.settings.description.is_empty() {
        r.root.settings.description = string_at(v, &["description"]).unwrap_or_default();
    }
}

/// The folder with its auth and headers, which the collection applies to the
/// requests it holds.
fn folder_of(v: &Value, ctx: &mut Ctx) -> FolderNode {
    let name = string_at(v, &["name"]).unwrap_or_default();
    let auth = auth_of(v, &name, ctx);
    FolderNode {
        id: string_at(v, &["id"]).unwrap_or_default(),
        parent: string_at(v, &["folder_id", "folderId"]).unwrap_or_default(),
        name,
        description: string_at(v, &["description"]),
        auth,
        headers: kv_list(field(v, &["headers"])),
    }
}

/// An environment: one under the workspace fills the collection variables,
/// the rest become import environments. Disabled variables drop.
fn environment_of(v: &Value, r: &mut ImportResult) {
    let vars: Vec<(String, String)> = field(v, &["variables"])
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter(|e| !is_disabled(e))
                .filter_map(|e| {
                    let name = string_at(e, &["name"])?;
                    Some((name, string_at(e, &["value"]).unwrap_or_default()))
                })
                .collect()
        })
        .unwrap_or_default();
    if string_at(v, &["parent_model", "parentModel"]).as_deref() == Some("environment") {
        r.environments.push(ImportEnvironment {
            name: string_at(v, &["name"]).unwrap_or_default(),
            variables: vars,
        });
    } else {
        r.variables.extend(vars);
    }
}

/// The request the task maps: URL, method, headers, parameters, body, auth
/// and description. The id and the plugin settings stay behind.
fn request_of(v: &Value, item: &str, ctx: &mut Ctx) -> RequestNode {
    let description = string_at(v, &["description"]).unwrap_or_default();
    let request = HttpRequest {
        method: string_at(v, &["method"])
            .unwrap_or_else(|| "GET".into())
            .to_ascii_uppercase(),
        url: string_at(v, &["url"]).unwrap_or_default(),
        params: field(v, &["url_parameters", "urlParameters"])
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    // A name that starts with `:` is a path placeholder of
                    // the URL, not a parameter to send.
                    .filter(|p| !string_at(p, &["name"]).unwrap_or_default().starts_with(':'))
                    .map(|p| {
                        let mut kv = KeyValue::new(
                            string_at(p, &["name"]).unwrap_or_default(),
                            string_at(p, &["value"]).unwrap_or_default(),
                        );
                        kv.enabled = !is_disabled(p);
                        kv
                    })
                    .collect()
            })
            .unwrap_or_default(),
        headers: kv_list(field(v, &["headers"])),
        body: body_of(v, item, ctx),
        auth: auth_of(v, item, ctx),
        options: HttpOptions::default(),
        origin: None,
        common: RequestCommon {
            description,
            ..Default::default()
        },
    };
    RequestNode {
        parent: parent_of(v),
        name: string_at(v, &["name"]).unwrap_or_else(|| "Request".into()),
        request,
    }
}

/// The id of the folder that holds the resource, `""` for the root.
fn parent_of(v: &Value) -> String {
    string_at(v, &["folder_id", "folderId"]).unwrap_or_default()
}

/// The `authentication_type` + `authentication` pair. An absent type
/// inherits the auth of the parent folder or workspace.
fn auth_of(v: &Value, item: &str, ctx: &mut Ctx) -> Auth {
    let kind = string_at(v, &["authentication_type", "authenticationType"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    let map = field(v, &["authentication"]);
    let at = |key: &str| map.and_then(|m| string_at(m, &[key])).unwrap_or_default();
    match kind.as_str() {
        "" => Auth::Inherit,
        "none" => Auth::None,
        "basic" => Auth::Basic {
            username: at("username"),
            password: at("password"),
        },
        "bearer" => Auth::Bearer { token: at("token") },
        "apikey" => Auth::ApiKey {
            key: at("key"),
            value: at("value"),
            location: match at("location").to_ascii_lowercase().as_str() {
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

/// The body the `body_type` names; the fields live in the `body` map.
fn body_of(v: &Value, item: &str, ctx: &mut Ctx) -> Body {
    let kind = string_at(v, &["body_type", "bodyType"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    let body = field(v, &["body"]).unwrap_or(&Value::Null);
    let text = || string_at(body, &["text"]).unwrap_or_default();
    match kind.as_str() {
        "" => Body::None,
        "application/json" => Body::Json { text: text() },
        "text/xml" | "text/plain" => Body::Raw {
            content_type: kind.clone(),
            text: text(),
        },
        "graphql" => Body::GraphQL {
            query: string_at(body, &["query"]).unwrap_or_default(),
            variables: match field(body, &["variables"]) {
                Some(Value::String(t)) => t.clone(),
                Some(other) => other.to_string(),
                None => Value::Null.to_string(),
            },
            operation_name: string_at(body, &["operation_name", "operationName"])
                .unwrap_or_default(),
        },
        "application/x-www-form-urlencoded" => Body::Form {
            fields: field(body, &["form"])
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter(|p| !is_disabled(p) && string_at(p, &["file"]).is_none())
                        .map(|p| {
                            KeyValue::new(
                                string_at(p, &["name"]).unwrap_or_default(),
                                string_at(p, &["value"]).unwrap_or_default(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        "multipart/form-data" => Body::Multipart {
            parts: field(body, &["form"])
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .map(|p| MultipartPart {
                            name: string_at(p, &["name"]).unwrap_or_default(),
                            kind: match string_at(p, &["file"]) {
                                Some(path) => PartKind::File {
                                    path,
                                    filename: None,
                                },
                                None => PartKind::Text {
                                    value: string_at(p, &["value"]).unwrap_or_default(),
                                },
                            },
                            content_type: String::new(),
                            enabled: !is_disabled(p),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        "binary" => {
            ctx.skip(item, "its binary body was not imported");
            Body::None
        }
        "other" => Body::Raw {
            content_type: "text/plain".into(),
            text: text(),
        },
        other => {
            ctx.skip(item, format!("its \"{other}\" body is not supported"));
            Body::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sendito_core::Request;
    use std::path::PathBuf;

    /// Writes the files of a synced workspace into a fresh directory.
    fn dir(files: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let p: PathBuf = d.path().join(name);
            std::fs::write(p, text).unwrap();
        }
        d
    }

    const WORKSPACE: &str = r#"model: workspace
id: wk_1
name: Yaak demo
description: A demo workspace
"#;

    const USERS_FOLDER: &str = r#"model: folder
id: fld_users
name: Users
description: User endpoints
sort_priority: 1
"#;

    const ADMIN_FOLDER: &str = r#"model: folder
id: fld_admin
folder_id: fld_users
name: Admin
sort_priority: 1.5
"#;

    const LIST_USERS: &str = r#"model: http_request
id: req_list
folder_id: fld_users
name: List users
method: GET
url: "${[ base_url ]}/users"
sort_priority: 1
url_parameters:
  - name: page
    value: "1"
  - name: ":id"
    value: "7"
headers:
  - name: X-Debug
    value: "1"
    enabled: false
"#;

    const CREATE_USER: &str = r#"model: http_request
id: req_create
folder_id: fld_users
name: Create user
method: POST
url: "${[ base_url ]}/users"
sort_priority: 2
body_type: application/json
body:
  text: '{"name": "Ada"}'
authentication_type: bearer
authentication:
  token: t0k3n
"#;

    const LOGIN: &str = r#"model: http_request
id: req_login
folder_id: fld_users
name: Login
method: POST
url: "${[ base_url ]}/login"
sort_priority: 3
body_type: application/x-www-form-urlencoded
body:
  form:
    - name: user
      value: ada
    - name: pass
      value: secret
authentication_type: basic
authentication:
  username: ada
  password: s3cret
"#;

    const GREET_GRPC: &str = r#"model: grpc_request
id: req_greet
folder_id: fld_admin
name: Greet
method: unary
url: grpc://localhost:50051
"#;

    const PLUGIN: &str = r#"model: plugin
id: plg_1
name: Something
"#;

    const DEV_ENV: &str = r#"model: environment
id: env_dev
name: dev
parent_model: workspace
variables:
  - name: base_url
    value: http://localhost:3000
  - name: token
    value: ""
    enabled: false
"#;

    const STAGE_ENV: &str = r#"model: environment
id: env_stage
name: stage
parent_model: environment
variables:
  - name: token
    value: t0k3n
"#;

    fn sample_dir() -> tempfile::TempDir {
        dir(&[
            ("workspace.yaml", WORKSPACE),
            ("users.yaml", USERS_FOLDER),
            ("admin.yaml", ADMIN_FOLDER),
            ("list-users.yaml", LIST_USERS),
            ("create-user.yaml", CREATE_USER),
            ("login.yaml", LOGIN),
            ("greet.yaml", GREET_GRPC),
            ("plugin.yaml", PLUGIN),
            ("dev.yaml", DEV_ENV),
            ("stage.yaml", STAGE_ENV),
        ])
    }

    #[test]
    fn imports_a_directory_of_synced_files() {
        let d = sample_dir();
        assert!(is_yaak_dir(d.path()));
        let r = import_dir(d.path()).unwrap();

        assert_eq!(r.root.name, "Yaak demo");
        assert_eq!(r.root.settings.description, "A demo workspace");
        assert!(
            r.variables
                .contains(&("base_url".into(), "http://localhost:3000".into()))
        );
        assert!(!r.variables.iter().any(|(n, _)| n == "token"));

        let users = &r.root.folders[0];
        assert_eq!(users.name, "Users");
        assert_eq!(users.settings.description, "User endpoints");
        let admin = &users.folders[0];
        assert_eq!(admin.name, "Admin");
        assert!(admin.requests.is_empty());

        let names: Vec<_> = users.requests.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["List users", "Create user", "Login"]);

        let [
            (_, Request::Http(list)),
            (_, Request::Http(create)),
            (_, Request::Http(login)),
        ] = &users.requests[..]
        else {
            panic!("three HTTP requests expected");
        };
        assert_eq!(list.url, "${[ base_url ]}/users");
        assert_eq!(list.params.len(), 1);
        assert_eq!(list.params[0].name, "page");
        assert!(!list.headers[0].enabled);

        assert_eq!(
            create.body,
            Body::Json {
                text: r#"{"name": "Ada"}"#.into()
            }
        );
        assert_eq!(
            create.auth,
            Auth::Bearer {
                token: "t0k3n".into()
            }
        );

        assert_eq!(
            login.body,
            Body::Form {
                fields: vec![
                    KeyValue::new("user", "ada"),
                    KeyValue::new("pass", "secret"),
                ]
            }
        );
        assert_eq!(
            login.auth,
            Auth::Basic {
                username: "ada".into(),
                password: "s3cret".into(),
            }
        );

        let skipped: Vec<_> = r
            .skipped
            .iter()
            .map(|s| (s.item.as_str(), s.reason.as_str()))
            .collect();
        assert_eq!(
            skipped,
            [
                ("plugin.yaml", "its model is not one Sendito imports"),
                ("Admin / Greet", "it is not an HTTP request"),
            ]
        );

        assert_eq!(r.environments.len(), 1);
        assert_eq!(r.environments[0].name, "stage");
        assert_eq!(
            r.environments[0].variables,
            [("token".to_string(), "t0k3n".to_string())]
        );
    }

    #[test]
    fn imports_the_exported_document() {
        const EXPORT: &str = r#"{
  "workspaces": [
    {"id": "wk_1", "name": "Exported", "description": "From the export"}
  ],
  "environments": [
    {"id": "env_dev", "workspaceId": "wk_1", "name": "dev", "parentModel": "workspace",
     "variables": [{"name": "host", "value": "localhost"}]},
    {"id": "env_qa", "name": "qa", "parentModel": "environment",
     "variables": [{"name": "host", "value": "qa.internal"}]}
  ],
  "folders": [
    {"id": "fld_users", "workspaceId": "wk_1", "name": "Users", "sortPriority": 1},
    {"id": "fld_admin", "workspaceId": "wk_1", "folderId": "fld_users", "name": "Admin", "sortPriority": 2}
  ],
  "httpRequests": [
    {"id": "req_gql", "workspaceId": "wk_1", "folderId": "fld_users", "name": "Pull",
     "method": "POST", "url": "${[ host ]}/graphql", "sortPriority": 1,
     "bodyType": "graphql",
     "body": {"query": "query { users }", "variables": {"x": 1}, "operationName": "Users"}},
    {"id": "req_key", "workspaceId": "wk_1", "name": "Keyed", "method": "GET",
     "url": "${[ host ]}/me", "sortPriority": 2,
     "authenticationType": "apikey",
     "authentication": {"key": "X-Key", "value": "k", "location": "query"},
     "urlParameters": [{"name": "full", "value": "1", "enabled": false}]}
  ],
  "websocketRequests": [
    {"id": "req_ws", "workspaceId": "wk_1", "name": "Stream", "url": "ws://x"}
  ]
}"#;

        let v: Value = serde_json::from_str(EXPORT).unwrap();
        assert!(is_yaak_export(&v));
        let r = import_export(EXPORT).unwrap();

        assert_eq!(r.root.name, "Exported");
        assert_eq!(r.variables, [("host".to_string(), "localhost".to_string())]);

        let users = &r.root.folders[0];
        assert_eq!(users.name, "Users");
        assert_eq!(users.folders[0].name, "Admin");
        assert!(r.root.requests.iter().any(|(n, _)| n == "Keyed"));

        let (_, Request::Http(pull)) = &users.requests[0] else {
            panic!("Pull expected in Users");
        };
        assert_eq!(pull.url, "${[ host ]}/graphql");
        assert_eq!(
            pull.body,
            Body::GraphQL {
                query: "query { users }".into(),
                variables: r#"{"x":1}"#.into(),
                operation_name: "Users".into(),
            }
        );

        let (_, Request::Http(keyed)) = &r.root.requests[0] else {
            panic!("Keyed expected at the root");
        };
        assert_eq!(
            keyed.auth,
            Auth::ApiKey {
                key: "X-Key".into(),
                value: "k".into(),
                location: ApiKeyLocation::Query,
            }
        );
        assert_eq!(keyed.params.len(), 1);
        assert!(!keyed.params[0].enabled);

        let skipped: Vec<_> = r
            .skipped
            .iter()
            .map(|s| (s.item.as_str(), s.reason.as_str()))
            .collect();
        assert_eq!(skipped, [("Stream", "it is not an HTTP request")]);

        assert_eq!(r.environments[0].name, "qa");
        assert_eq!(
            r.environments[0].variables,
            [("host".to_string(), "qa.internal".to_string())]
        );
    }
}
