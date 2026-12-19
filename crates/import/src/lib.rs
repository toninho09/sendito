//! Import from Postman Collection v2.1 and curl; export to curl.

pub mod bruno;
pub mod codegen;
pub mod curl;
pub mod har;
pub mod hoppscotch;
pub mod http_file;
pub mod insomnia;
pub mod openapi;
pub mod postman;
pub mod thunder_client;
pub mod yaak;

use sendito_core::Request;
use sendito_core::model::{Auth, FolderSettings, HttpRequest, KeyValue};
use sendito_store::collection::{
    Collection, join_rel, validate_folder_name, validate_name, validate_request_name,
};
use sendito_store::env::{COLLECTION_ENV, EnvVar, Envs, VarSource};
use serde_json::Value;
use std::path::Path;

/// An imported tree, not yet written to disk.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportFolder {
    pub name: String,
    /// What the folder gives the requests below it (its `folder.toml`).
    pub settings: sendito_core::model::FolderSettings,
    pub folders: Vec<ImportFolder>,
    pub requests: Vec<(String, Request)>,
    /// Saved example responses, by the index of their request in `requests`.
    pub examples: std::collections::BTreeMap<usize, Vec<sendito_store::examples::Example>>,
}

impl ImportFolder {
    pub fn count_requests(&self) -> usize {
        self.requests.len()
            + self
                .folders
                .iter()
                .map(ImportFolder::count_requests)
                .sum::<usize>()
    }
}

/// Something that was not imported, or imported differently, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// Where it was found, e.g. `Users / Create user`.
    pub item: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportResult {
    pub root: ImportFolder,
    /// Collection-level variables (written to the collection environment).
    pub variables: Vec<(String, String)>,
    /// Selectable environments imported alongside the collection.
    pub environments: Vec<ImportEnvironment>,
    pub skipped: Vec<Skipped>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportEnvironment {
    pub name: String,
    pub variables: Vec<(String, String)>,
}

/// Recognized collection formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Postman,
    Insomnia,
    Bruno,
    OpenApi,
    Swagger,
    HttpFile,
    Har,
    ThunderClient,
    Yaak,
    Hoppscotch,
    Apifox,
}

impl ImportFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Postman => "Postman",
            Self::Insomnia => "Insomnia",
            Self::Bruno => "Bruno",
            Self::OpenApi => "OpenAPI",
            Self::Swagger => "Swagger",
            Self::HttpFile => ".http file",
            Self::Har => "HAR",
            Self::ThunderClient => "Thunder Client",
            Self::Yaak => "Yaak",
            Self::Hoppscotch => "Hoppscotch",
            Self::Apifox => "Apifox",
        }
    }
}

/// A folder found in an imported workspace, before the tree is built.
pub(crate) struct FolderNode {
    pub id: String,
    pub parent: String,
    pub name: String,
    pub description: Option<String>,
    pub auth: Auth,
    pub headers: Vec<KeyValue>,
}

/// A request found in an imported workspace, before the tree is built.
pub(crate) struct RequestNode {
    pub parent: String,
    pub name: String,
    pub request: HttpRequest,
}

/// Skips gathered while one import runs.
pub(crate) struct Ctx {
    pub skipped: Vec<Skipped>,
}

impl Ctx {
    pub(crate) fn skip(&mut self, item: &str, reason: impl Into<String>) {
        self.skipped.push(Skipped {
            item: item.into(),
            reason: reason.into(),
        });
    }
}

/// Folds the flat folder and request lists into the folder tree. Requests
/// whose parent is unknown go to the root.
pub(crate) fn assemble(folders: Vec<FolderNode>, requests: Vec<RequestNode>, r: &mut ImportResult) {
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
fn build_tree(folders: &[FolderNode], requests: &[RequestNode], parent: &str) -> Vec<ImportFolder> {
    let mut out = Vec::new();
    for f in folders.iter().filter(|f| f.parent == parent) {
        let mut folder = ImportFolder {
            name: f.name.clone(),
            settings: FolderSettings {
                description: f.description.clone().unwrap_or_default(),
                auth: f.auth.clone(),
                headers: f.headers.clone(),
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

/// The `folder / name` label a skip cites.
pub(crate) fn label(folders: &[FolderNode], parent: &str, name: &str) -> String {
    match folders.iter().find(|f| f.id == parent) {
        Some(f) => format!("{} / {name}", f.name),
        None => name.to_string(),
    }
}

/// A JSON string value, `""` for anything else.
pub(crate) fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        _ => String::new(),
    }
}

/// The first non-empty string value among the keys.
pub(crate) fn string_at(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| v.get(*k).map(s))
        .filter(|s| !s.is_empty())
}

/// `isDisabled` in an export, `enabled: false` in a file.
pub(crate) fn is_disabled(v: &Value) -> bool {
    if let Some(d) = v.get("isDisabled").and_then(Value::as_bool) {
        return d;
    }
    v.get("enabled").and_then(Value::as_bool) == Some(false)
}

/// The `{name, value, enabled}` list under one key.
pub(crate) fn kv_list(v: Option<&Value>) -> Vec<KeyValue> {
    v.and_then(Value::as_array)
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

/// An OpenAPI or Swagger document as an import. An Apifox export is an
/// OpenAPI document with `x-apifox-folder` or `x-apifox-project` fields.
fn import_openapi(doc: &serde_json::Value) -> Result<(ImportFormat, ImportResult), String> {
    let format = if openapi::is_apifox(doc) {
        ImportFormat::Apifox
    } else if openapi::is_swagger(doc) {
        ImportFormat::Swagger
    } else {
        ImportFormat::OpenApi
    };
    openapi::import(doc).map(|r| (format, r))
}

/// Detect a JSON export without falling back after a recognized format fails.
pub fn import_json(text: &str) -> Result<(ImportFormat, ImportResult), String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    if openapi::is_openapi(&value) {
        return import_openapi(&value);
    }
    if har::is_har(&value) {
        return har::import(text).map(|r| (ImportFormat::Har, r));
    }
    if thunder_client::is_thunder_client(&value) {
        return thunder_client::import_value(&value).map(|r| (ImportFormat::ThunderClient, r));
    }
    if yaak::is_yaak_export(&value) {
        return yaak::import_export(text).map(|r| (ImportFormat::Yaak, r));
    }
    if hoppscotch::is_environment(&value) {
        return hoppscotch::import_environment(&value).map(|r| (ImportFormat::Hoppscotch, r));
    }
    if hoppscotch::is_collection(&value) {
        return hoppscotch::import_collection(&value).map(|r| (ImportFormat::Hoppscotch, r));
    }
    if value.get("__export_format").is_some() {
        insomnia::import(text).map(|result| (ImportFormat::Insomnia, result))
    } else {
        postman::import(text)
            .map(|result| (ImportFormat::Postman, result))
            .map_err(|e| e.to_string())
    }
}

/// Detect a Thunder Client directory, a Yaak directory, a Bruno directory, a
/// `.http` file, an OpenAPI / Swagger document (JSON or YAML) or a
/// Postman/Insomnia JSON file.
pub fn import_path(path: &std::path::Path) -> Result<(ImportFormat, ImportResult), String> {
    if path.is_dir() {
        let collection = path.join("thunderCollection.json");
        if collection.is_file() {
            let text = std::fs::read_to_string(&collection)
                .map_err(|e| format!("{}: {e}", collection.display()))?;
            let mut result = thunder_client::import(&text)?;
            thunder_client::environments(&path.join("thunderEnvironment.json"), &mut result);
            return Ok((ImportFormat::ThunderClient, result));
        }
        if yaak::is_yaak_dir(path) {
            return yaak::import_dir(path).map(|result| (ImportFormat::Yaak, result));
        }
        return bruno::import(path).map(|result| (ImportFormat::Bruno, result));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if path.file_name().and_then(|n| n.to_str()) == Some("thunderCollection.json") {
        let mut result = thunder_client::import(&text)?;
        thunder_client::environments(&path.with_file_name("thunderEnvironment.json"), &mut result);
        return Ok((ImportFormat::ThunderClient, result));
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let (format, mut result) = match ext.as_str() {
        "http" | "rest" => http_file::import_path(path, &text).map(|r| (ImportFormat::HttpFile, r)),
        "yaml" | "yml" => {
            let value: serde_json::Value =
                serde_norway::from_str(&text).map_err(|e| format!("not valid YAML: {e}"))?;
            if !openapi::is_openapi(&value) {
                return Err("a YAML file must be an OpenAPI or Swagger document".into());
            }
            import_openapi(&value)
        }
        _ => import_json(&text),
    }?;
    if format == ImportFormat::Apifox {
        apifox_environments(path, &mut result);
    }
    Ok((format, result))
}

/// Reads the `<stem>.environments.json` file that sits next to an Apifox
/// spec. A missing file imports no environment.
fn apifox_environments(path: &std::path::Path, result: &mut ImportResult) {
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return;
    };
    let env_path = path.with_file_name(format!("{stem}.environments.json"));
    let Ok(text) = std::fs::read_to_string(&env_path) else {
        return;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        result.skipped.push(Skipped {
            item: env_path.display().to_string(),
            reason: "the Apifox environments file is not valid JSON".into(),
        });
        return;
    };
    let list = match value.get("environments").and_then(|e| e.as_array()) {
        Some(list) => Some(list),
        None => value.as_array(),
    };
    for item in list.into_iter().flatten() {
        let Some(name) = item
            .get("name")
            .and_then(|n| n.as_str())
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        let mut variables = Vec::new();
        if let Some(url) = item
            .get("serverList")
            .and_then(|s| s.as_array())
            .and_then(|s| s.first())
            .and_then(|s| s.get("url"))
            .and_then(|u| u.as_str())
            .filter(|u| !u.is_empty())
        {
            variables.push(("baseUrl".into(), url.to_string()));
        }
        let vars_list = ["variableList", "envVariableList", "variables"]
            .iter()
            .find_map(|n| {
                item.get(n)
                    .and_then(|v| v.as_array())
                    .filter(|a| !a.is_empty())
            });
        for var in vars_list.into_iter().flatten() {
            let Some(key) = var
                .get("key")
                .or_else(|| var.get("name"))
                .and_then(|k| k.as_str())
                .filter(|k| !k.is_empty())
            else {
                continue;
            };
            let value = match var.get("value").or_else(|| var.get("initialValue")) {
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
                None => continue,
            };
            if !variables.iter().any(|(n, _)| n == key) {
                variables.push((key.to_string(), value));
            }
        }
        if !result.environments.iter().any(|e| e.name == name) {
            result.environments.push(ImportEnvironment {
                name: name.into(),
                variables,
            });
        }
    }
}

/// HTTP fields for curl and .http exports. SSE keeps an unbuffered transport.
pub fn http_export_request(
    request: &sendito_core::Request,
    scope: &sendito_core::Scope,
) -> Option<sendito_core::HttpRequest> {
    match request {
        sendito_core::Request::Http(http) => Some(http.clone()),
        sendito_core::Request::Sse(sse) => {
            let mut http = sse.http_request();
            http.options.timeout_ms = None;
            if !http.headers.iter().any(|h| {
                h.enabled
                    && scope
                        .render(&h.name)
                        .text
                        .trim()
                        .eq_ignore_ascii_case("accept")
            }) {
                http.headers
                    .push(sendito_core::KeyValue::new("Accept", "text/event-stream"));
            }
            Some(http)
        }
        _ => None,
    }
}

/// Render URL query and form fields while keeping unresolved placeholders
/// readable instead of percent-encoding their braces in exported commands.
pub(crate) fn preserve_export_templates(
    req: &sendito_core::HttpRequest,
    scope: &sendito_core::Scope,
    resolved: &mut sendito_core::resolve::ResolvedHttp,
) {
    use sendito_core::model::{ApiKeyLocation, Auth, Body};
    use sendito_core::resolve::{ResolvedBody, form_urlencode, normalize_url, query_encode};
    use sendito_core::template::Segment;
    fn encode(text: &str, f: fn(&str) -> String) -> String {
        let mut out = String::new();
        for part in sendito_core::template::parse(text) {
            match part {
                Segment::Text(s) => out.push_str(&f(s)),
                Segment::Var { span, .. } => out.push_str(&text[span]),
            }
        }
        out
    }
    let mut pairs: Vec<(String, String)> = req
        .params
        .iter()
        .filter(|p| p.enabled && !p.name.is_empty())
        .map(|p| (scope.render(&p.name).text, scope.render(&p.value).text))
        .collect();
    if let Auth::ApiKey {
        key,
        value,
        location: ApiKeyLocation::Query,
    } = &req.auth
    {
        pairs.push((scope.render(key).text, scope.render(value).text));
    }
    if !pairs.is_empty() {
        let base = normalize_url(&scope.render(&req.url).text);
        let (before, fragment) = base
            .find('#')
            .map(|i| base.split_at(i))
            .unwrap_or((&base, ""));
        let mut url = before.to_string();
        if !url.contains('?') {
            url.push('?');
        } else if !url.ends_with('?') && !url.ends_with('&') {
            url.push('&');
        }
        url.push_str(
            &pairs
                .iter()
                .map(|(k, v)| format!("{}={}", encode(k, query_encode), encode(v, query_encode)))
                .collect::<Vec<_>>()
                .join("&"),
        );
        url.push_str(fragment);
        resolved.url = url;
    }
    if let Body::Form { fields } = &req.body {
        let body = fields
            .iter()
            .filter(|f| f.enabled && !f.name.is_empty())
            .map(|f| {
                format!(
                    "{}={}",
                    encode(&scope.render(&f.name).text, form_urlencode),
                    encode(&scope.render(&f.value).text, form_urlencode)
                )
            })
            .collect::<Vec<_>>()
            .join("&");
        resolved.body = ResolvedBody::Bytes(body.into_bytes());
    }
}

/// The request and scope an export renders: with `include_secrets` false,
/// secret variables stay `{{placeholders}}` and the scope is empty.
pub(crate) fn export_source(
    req: &sendito_core::HttpRequest,
    scope: &sendito_core::Scope,
    include_secrets: bool,
) -> (sendito_core::HttpRequest, sendito_core::Scope) {
    if include_secrets {
        return (req.clone(), scope.clone());
    }
    let template = match sendito_core::resolve::mask_request(&Request::Http(req.clone()), scope) {
        Request::Http(h) => h,
        _ => req.clone(),
    };
    (template, sendito_core::Scope::new())
}

/// A request ready for an export that writes the auth its own way (curl,
/// code): Basic, Digest and AWS credentials stay in `src.auth`, the OAuth
/// and JWT tokens and the AWS session token are headers of `resolved`.
pub(crate) struct Prepared {
    pub(crate) src: sendito_core::HttpRequest,
    pub(crate) scope: sendito_core::Scope,
    pub(crate) resolved: sendito_core::resolve::ResolvedHttp,
    /// The request sets its own `Authorization` header: the auth is not added.
    pub(crate) own_authorization: bool,
}

impl Prepared {
    /// `text` rendered with the export scope.
    pub(crate) fn render(&self, text: &str) -> String {
        self.scope.render(text).text
    }
}

/// Resolves `req` for an export; `Err` is the reason a body cannot be sent.
pub(crate) fn prepare(
    req: &sendito_core::HttpRequest,
    scope: &sendito_core::Scope,
    include_secrets: bool,
    base_dir: &Path,
) -> Result<Prepared, String> {
    use sendito_core::model::Auth;
    use sendito_core::resolve::ResolvedBody;
    let (src, sc) = export_source(req, scope, include_secrets);
    let mut no_auth = src.clone();
    no_auth.auth = match &src.auth {
        Auth::Basic { .. } | Auth::OAuth { .. } => Auth::None,
        other => other.clone(),
    };
    let mut r = sendito_core::resolve::resolve_http(&no_auth, &sc, base_dir);
    preserve_export_templates(&no_auth, &sc, &mut r);
    if let ResolvedBody::Invalid(message) = &r.body {
        return Err(message.clone());
    }
    let own_authorization = r
        .headers
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("authorization"));
    if !own_authorization {
        match &src.auth {
            Auth::OAuth { name } => r.headers.push((
                "Authorization".into(),
                format!("Bearer {}", oauth_placeholder(&sc.render(name).text)),
            )),
            // Signed when Sendito sends: a JWT has no value until then.
            Auth::Jwt { .. } => r
                .headers
                .push(("Authorization".into(), format!("Bearer {JWT_PLACEHOLDER}"))),
            Auth::AwsSigV4 { session_token, .. } if !session_token.is_empty() => r
                .headers
                .push(("X-Amz-Security-Token".into(), sc.render(session_token).text)),
            _ => {}
        }
    }
    Ok(Prepared {
        src,
        scope: sc,
        resolved: r,
        own_authorization,
    })
}

/// Placeholder for a JWT in exports: Sendito signs it when it sends.
pub(crate) const JWT_PLACEHOLDER: &str = "{{sendito_jwt}}";

/// Placeholder for an OAuth token in formats that cannot access the keychain.
pub(crate) fn oauth_placeholder(identity: &str) -> String {
    if identity.is_empty()
        || !identity
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        "{{oauth_token}}".into()
    } else {
        format!("{{{{oauth.{identity}}}}}")
    }
}

/// Makes a file-system-safe, unique name.
pub fn safe_name(name: &str, taken: &mut Vec<String>) -> String {
    unique_name(name, taken, validate_name)
}

/// [`safe_name`] for a folder: a name ending in `.examples` is reserved for a
/// request's saved examples.
pub fn safe_folder_name(name: &str, taken: &mut Vec<String>) -> String {
    unique_name(name, taken, validate_folder_name)
}

/// [`safe_name`] for a request: `folder` is the folder settings file.
pub fn safe_request_name(name: &str, taken: &mut Vec<String>) -> String {
    unique_name(name, taken, validate_request_name)
}

fn unique_name(
    name: &str,
    taken: &mut Vec<String>,
    valid: fn(&str) -> sendito_store::Result<()>,
) -> String {
    let mut s: String = name
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | '\0') || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    while s.starts_with('.') {
        s.remove(0);
    }
    if s.is_empty() {
        s = "untitled".into();
    }
    if s.len() > 120 {
        let mut cut = 120;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
    }
    let base = s.trim().to_string();
    let mut candidate = base.clone();
    let mut i = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&candidate)) || valid(&candidate).is_err() {
        candidate = format!("{base} ({i})");
        i += 1;
        if i > 10_000 {
            candidate = format!("untitled {i}");
            break;
        }
    }
    taken.push(candidate.clone());
    candidate
}

/// What [`write`] created.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WriteReport {
    pub folder: String,
    pub requests: usize,
    pub folders: usize,
    pub variables: usize,
    pub environments: usize,
    pub variable_conflicts: Vec<String>,
    pub renamed_environments: Vec<(String, String)>,
    /// OpenAPI re-import: requests whose generated fields were rewritten,
    /// as their collection paths.
    pub updated: Vec<String>,
    /// OpenAPI re-import: requests of this spec that the spec no longer has.
    pub needs_action: Vec<String>,
}

/// The stable name of a spec file: relative to the collection root when the
/// spec lives in it, else its path as given.
fn spec_file_of(coll: &Collection, spec: &Path) -> String {
    let abs = std::fs::canonicalize(spec).unwrap_or_else(|_| spec.to_path_buf());
    let root = std::fs::canonicalize(&coll.root).unwrap_or_else(|_| coll.root.clone());
    if let Ok(rest) = abs.strip_prefix(&root) {
        return rest
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
    }
    abs.to_string_lossy().into_owned()
}

/// How an imported request links to the operation it came from: by
/// `operationId` when the spec has one, else by `method` and `path`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum OpKey {
    Id(String),
    MethodPath(String, String),
}

fn origin_key(o: &sendito_core::model::Origin) -> OpKey {
    match &o.operation {
        Some(id) => OpKey::Id(id.clone()),
        None => OpKey::MethodPath(o.method.clone(), o.path.clone()),
    }
}

/// A request in the collection that a spec import built.
struct ExistingOrigin {
    rel: String,
    name: String,
    request: sendito_core::model::HttpRequest,
}

/// The match state of one re-import: the requests of the collection built
/// from a spec, the ones this import matched, and the rewrites it queued.
struct MatchState {
    existing: Vec<ExistingOrigin>,
    used: Vec<bool>,
    updated: Vec<(String, sendito_core::model::HttpRequest)>,
    file: String,
}

impl MatchState {
    /// The first unmatched request of the same spec file whose origin names
    /// the same operation. A request of another spec file is not touched.
    fn take_match(&mut self, o: &sendito_core::model::Origin) -> Option<usize> {
        let key = origin_key(o);
        for (i, e) in self.existing.iter().enumerate() {
            if self.used[i] {
                continue;
            }
            if let Some(eo) = &e.request.origin
                && eo.file == self.file
                && origin_key(eo) == key
            {
                self.used[i] = true;
                return Some(i);
            }
        }
        None
    }
}

/// Copies the fields the spec generates over an existing request: the path of
/// the URL (after the base variable), the params, the headers and the body.
/// Name, folder, description, auth, scripts, examples and options stay. A URL
/// that no longer starts with the base variable is the user's: it stays too.
fn apply_generated(
    existing: &sendito_core::model::HttpRequest,
    generated: &sendito_core::model::HttpRequest,
    file: &str,
) -> sendito_core::model::HttpRequest {
    const BASE: &str = "{{baseUrl}}";
    let mut up = existing.clone();
    if let Some((_, path)) = generated.url.split_once(BASE)
        && let Some(i) = existing.url.find(BASE)
    {
        up.url = format!("{}{}", &existing.url[..i + BASE.len()], path);
    }
    up.params = generated.params.clone();
    up.headers = generated.headers.clone();
    up.body = generated.body.clone();
    if let Some(o) = &generated.origin {
        up.origin = Some(sendito_core::model::Origin {
            file: file.to_string(),
            ..o.clone()
        });
    }
    up
}

/// The tree to write fresh on a re-import: matched requests leave it and the
/// folders that keep nothing go with them. The examples of the kept requests
/// follow their new index.
fn plan_folder(f: &ImportFolder, st: &mut MatchState) -> ImportFolder {
    let mut out = ImportFolder {
        name: f.name.clone(),
        settings: f.settings.clone(),
        ..Default::default()
    };
    for sub in &f.folders {
        let p = plan_folder(sub, st);
        if !p.requests.is_empty() || !p.folders.is_empty() {
            out.folders.push(p);
        }
    }
    for (i, (name, req)) in f.requests.iter().enumerate() {
        let mut matched = false;
        if let Request::Http(h) = req
            && let Some(o) = &h.origin
            && let Some(j) = st.take_match(o)
        {
            matched = true;
            let e = &st.existing[j];
            let up = apply_generated(&e.request, h, &st.file);
            if up != e.request {
                st.updated.push((e.rel.clone(), up));
            }
        }
        if matched {
            continue;
        }
        let ni = out.requests.len();
        let mut fresh = req.clone();
        if let Request::Http(h) = &mut fresh
            && let Some(o) = &mut h.origin
        {
            o.file = st.file.clone();
        }
        out.requests.push((name.clone(), fresh));
        if let Some(ex) = f.examples.get(&i) {
            out.examples.insert(ni, ex.clone());
        }
    }
    out
}

/// The tree to write when there is no spec file: the origin of every request
/// goes, so the file on disk holds only what it defines.
fn strip_origins(f: &ImportFolder) -> ImportFolder {
    let mut out = ImportFolder {
        name: f.name.clone(),
        settings: f.settings.clone(),
        ..Default::default()
    };
    for sub in &f.folders {
        out.folders.push(strip_origins(sub));
    }
    for (i, (name, req)) in f.requests.iter().enumerate() {
        let req = match req {
            Request::Http(h) => Request::Http(sendito_core::model::HttpRequest {
                origin: None,
                ..h.clone()
            }),
            other => other.clone(),
        };
        out.requests.push((name.clone(), req));
        if let Some(ex) = f.examples.get(&i) {
            out.examples.insert(i, ex.clone());
        }
    }
    out
}

/// Writes an import under `parent` in a new folder named after the root.
/// `spec` is the OpenAPI document file: it links every imported request to
/// its operation, and a second import of the same spec updates the requests
/// it finds instead of duplicating them.
pub fn write(
    result: &ImportResult,
    coll: &Collection,
    envs: Option<&Envs>,
    parent: &str,
    spec: Option<&Path>,
) -> Result<WriteReport, sendito_store::StoreError> {
    sendito_store::collection::validate_rel(parent)?;
    let mut rep = WriteReport::default();
    let spec_file = spec.map(|p| spec_file_of(coll, p));
    // The requests of the collection that a spec import built.
    let mut existing: Vec<ExistingOrigin> = Vec::new();
    if spec_file.is_some() {
        for rel in coll.requests_under("")? {
            if let Ok(Request::Http(h)) = coll.load(&rel)
                && h.origin.is_some()
            {
                existing.push(ExistingOrigin {
                    name: sendito_store::collection::name_of(&rel)
                        .trim_end_matches(".toml")
                        .to_string(),
                    rel,
                    request: h,
                });
            }
        }
    }
    // Update the matched requests, prune them from the fresh tree, and list
    // the requests of this spec that the spec no longer has.
    let pending;
    if let Some(file) = &spec_file {
        let len = existing.len();
        let mut st = MatchState {
            existing,
            used: vec![false; len],
            updated: Vec::new(),
            file: file.clone(),
        };
        pending = plan_folder(&result.root, &mut st);
        for (rel, req) in st.updated {
            let name = sendito_store::collection::name_of(&rel)
                .trim_end_matches(".toml")
                .to_string();
            coll.save(&rel, &Request::Http(req))?;
            rep.updated.push(name);
        }
        for (i, e) in st.existing.iter().enumerate() {
            let Some(o) = &e.request.origin else {
                continue;
            };
            if !st.used[i] && o.file == *file {
                rep.needs_action
                    .push(format!("\"{}\" is not in the spec any more", e.name));
            }
        }
    } else {
        pending = strip_origins(&result.root);
    }
    let has_tree = !pending.requests.is_empty() || !pending.folders.is_empty();
    let mut taken: Vec<String> = std::fs::read_dir(coll.abs(parent))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    if has_tree {
        let name = safe_folder_name(&pending.name, &mut taken);
        let rel = coll.create_folder(parent, &name)?;
        rep.folder = rel.clone();
        write_folder(&pending, coll, &rel, &mut rep)?;
    }
    if let Some(envs) = envs
        && !result.variables.is_empty()
    {
        let mut env = envs.load(COLLECTION_ENV)?;
        for (k, v) in &result.variables {
            if env.get(k).is_none() {
                env.set(EnvVar {
                    name: k.clone(),
                    source: VarSource::Plain(v.clone()),
                });
                rep.variables += 1;
            } else {
                rep.variable_conflicts.push(k.clone());
            }
        }
        envs.save(&env)?;
    }
    if let Some(envs) = envs {
        let mut taken = envs.list();
        for imported in &result.environments {
            // `_…` names and `runtime` are reserved in a collection.
            let raw_name = if imported.name.starts_with('_')
                || imported.name == sendito_core::script::RUNTIME_LAYER
            {
                format!("env-{}", imported.name)
            } else {
                imported.name.clone()
            };
            let name = safe_name(&raw_name, &mut taken);
            if name != imported.name {
                rep.renamed_environments
                    .push((imported.name.clone(), name.clone()));
            }
            let mut env = sendito_store::env::EnvFile::new(&name);
            for (name, value) in &imported.variables {
                env.set(EnvVar {
                    name: name.clone(),
                    source: VarSource::Plain(value.clone()),
                });
            }
            envs.save(&env)?;
            rep.environments += 1;
        }
    }
    Ok(rep)
}

fn write_folder(
    f: &ImportFolder,
    coll: &Collection,
    rel: &str,
    rep: &mut WriteReport,
) -> Result<(), sendito_store::StoreError> {
    coll.save_folder(rel, &f.settings)?;
    let mut taken = Vec::new();
    for sub in &f.folders {
        let name = safe_folder_name(&sub.name, &mut taken);
        let r = coll.create_folder(rel, &name)?;
        rep.folders += 1;
        write_folder(sub, coll, &r, rep)?;
    }
    for (i, (name, req)) in f.requests.iter().enumerate() {
        let name = safe_request_name(name, &mut taken);
        let request_rel = coll.create_request(rel, &name, req)?;
        rep.requests += 1;
        for ex in f.examples.get(&i).into_iter().flatten() {
            let mut ex = ex.clone();
            ex.name = safe_name(&ex.name, &mut Vec::new());
            sendito_store::examples::save(coll, &request_rel, &ex)?;
        }
    }
    let _ = join_rel;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_tree_and_variables() {
        use sendito_core::model::{Auth, FolderSettings};
        let d = tempfile::tempdir().unwrap();
        sendito_store::init::init(d.path()).unwrap();
        let coll = Collection::new(d.path(), vec![]);
        let envs = Envs::new(
            d.path(),
            "t",
            std::sync::Arc::new(sendito_store::env::MemoryKeychain::default()),
        );
        let result = ImportResult {
            root: ImportFolder {
                name: "API/v1".into(),
                settings: FolderSettings {
                    auth: Auth::Bearer {
                        token: "{{t}}".into(),
                    },
                    ..Default::default()
                },
                folders: vec![ImportFolder {
                    name: "Users".into(),
                    settings: FolderSettings::default(),
                    folders: vec![],
                    requests: vec![
                        ("list".into(), Request::new_http()),
                        ("list".into(), Request::new_grpc()),
                        ("folder".into(), Request::new_http()),
                    ],
                    examples: [(
                        0,
                        vec![sendito_store::examples::Example {
                            name: "a/b".into(),
                            status: 201,
                            ..Default::default()
                        }],
                    )]
                    .into(),
                }],
                requests: vec![("ping".into(), Request::new_http())],
                examples: Default::default(),
            },
            variables: vec![("base".into(), "http://x".into())],
            environments: vec![],
            skipped: vec![],
        };
        let rep = write(&result, &coll, Some(&envs), "", None).unwrap();
        assert_eq!(rep.folder, "API-v1");
        assert_eq!((rep.requests, rep.folders, rep.variables), (4, 1, 1));
        assert!(d.path().join("API-v1/Users/list (2).toml").is_file());
        // The examples go next to their request, with a file-safe name.
        assert_eq!(
            sendito_store::examples::list(&coll, "API-v1/Users/list.toml").unwrap(),
            ["a-b"]
        );
        // A request named "folder" does not take the folder settings file.
        assert!(d.path().join("API-v1/Users/folder (2).toml").is_file());
        assert!(!d.path().join("API-v1/Users/folder.toml").exists());
        assert_eq!(
            coll.chain("API-v1/Users/list.toml").unwrap()[0].1,
            result.root.settings
        );
        // A second import gets a fresh folder and does not duplicate variables.
        let rep2 = write(&result, &coll, Some(&envs), "", None).unwrap();
        assert_eq!(rep2.folder, "API-v1 (2)");
        assert_eq!(rep2.variables, 0);
        assert_eq!(result.root.count_requests(), 4);
    }

    #[test]
    fn folder_names_ending_in_examples_are_renamed() {
        let d = tempfile::tempdir().unwrap();
        sendito_store::init::init(d.path()).unwrap();
        let coll = Collection::new(d.path(), vec![]);
        let result = ImportResult {
            root: ImportFolder {
                name: "Shots.examples".into(),
                folders: vec![ImportFolder {
                    name: "Nested.examples".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        let rep = write(&result, &coll, None, "", None).unwrap();
        assert_eq!(rep.folders, 1);
        assert!(
            d.path()
                .join("Shots.examples (2)/Nested.examples (2)")
                .is_dir()
        );
        assert!(!d.path().join("Shots.examples").exists());
    }

    #[test]
    fn exports_keep_secret_placeholders_in_query_and_form() {
        use sendito_core::model::{ApiKeyLocation, Auth, Body, HttpRequest, KeyValue};
        use sendito_core::vars::{Scope, VarValue};
        let mut scope = Scope::new();
        scope.set("env", "token", VarValue::secret("value & secret"));
        let req = HttpRequest {
            method: "POST".into(),
            url: "http://example.test/a?literal=%7B%7Bx%7D%7D#fragment".into(),
            params: vec![KeyValue::new("q", "prefix {{token}}")],
            auth: Auth::ApiKey {
                key: "api_key".into(),
                value: "{{token}}".into(),
                location: ApiKeyLocation::Query,
            },
            body: Body::Form {
                fields: vec![KeyValue::new("value", "{{token}}")],
            },
            ..Default::default()
        };
        let curl = super::curl::export(&req, &scope, false, std::path::Path::new("."));
        let file = super::http_file::export("test", &req, &scope, false, std::path::Path::new("."));
        for output in [&curl, &file] {
            assert!(
                output.contains(
                    "literal=%7B%7Bx%7D%7D&q=prefix%20{{token}}&api_key={{token}}#fragment"
                ),
                "{output}"
            );
            assert!(output.contains("value={{token}}"), "{output}");
            assert!(!output.contains("value & secret"));
        }
        let with_secret =
            super::http_file::export("test", &req, &scope, true, std::path::Path::new("."));
        assert!(with_secret.contains("api_key=value%20%26%20secret"));
        assert!(with_secret.ends_with("value=value+%26+secret"));
    }

    #[test]
    fn names() {
        let mut t = vec![];
        assert_eq!(safe_name("a/b", &mut t), "a-b");
        assert_eq!(safe_name("a/b", &mut t), "a-b (2)");
        assert_eq!(safe_name("..hidden", &mut t), "hidden");
        assert_eq!(safe_name("", &mut t), "untitled");
        assert_eq!(safe_name(&"x".repeat(300), &mut t).len(), 120);
    }
}
