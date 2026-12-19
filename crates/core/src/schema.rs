//! Response validation against the OpenAPI operation of an `[origin]`.
//!
//! The spec is read from `origin.file` (relative to the collection root, or
//! absolute) on every send: the check follows the spec on disk, not a cached
//! copy. The response schema is picked by status code and media type, the
//! OpenAPI schema keywords are turned into JSON Schema 2020-12, and the body
//! is checked against it. The result is one `schema` assertion. When the check
//! cannot run, no assertion appears.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::model::Origin;
use crate::script::{AssertResult, ResponseView};

/// Validates the response body of a request that has an `[origin]` against
/// the operation's response schema. Returns `None` when the check does not
/// run: no origin or root, a spec that is not OpenAPI 3, a response the spec
/// does not describe, a body that is not JSON, or a schema that does not
/// compile (an external `$ref`, for example).
pub fn response_check(
    origin: Option<&Origin>,
    root: &Path,
    view: &ResponseView<'_>,
) -> Option<AssertResult> {
    let origin = origin?;
    if origin.file.is_empty() || root.as_os_str().is_empty() {
        return None;
    }
    let path = if Path::new(&origin.file).is_absolute() {
        PathBuf::from(&origin.file)
    } else {
        origin
            .file
            .split('/')
            .fold(root.to_path_buf(), |p, part| p.join(part))
    };
    let text = std::fs::read_to_string(path).ok()?;
    // YAML is a superset of JSON: one parser reads both spellings.
    let doc: Value = serde_norway::from_str(&text).ok()?;
    let version = doc.get("openapi")?.as_str()?;
    let is_30 = version.starts_with("3.0");
    if !is_30 && !version.starts_with("3.1") {
        // Swagger 2.0 and anything older: no check.
        return None;
    }
    let op = doc
        .get("paths")?
        .get(origin.path.as_str())?
        .get(origin.method.to_lowercase().as_str())?;
    let responses = op.get("responses")?;
    let response = pick_code(responses, view.status)?;
    let content_type = view
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.split(';').next().unwrap_or("").trim().to_lowercase());
    let mut schema = pick_media(response.get("content")?, content_type.as_deref())?
        .get("schema")?
        .clone();
    let mut defs = doc
        .get("components")
        .and_then(|c| c.get("schemas"))
        .cloned();
    if is_30 {
        to_2020_12(&mut schema);
        if let Some(defs) = defs.as_mut() {
            to_2020_12(defs);
        }
    }
    // A `$ref` that points outside the document cannot resolve: no check.
    if !rewrite_refs(&mut schema) {
        return None;
    }
    if let Some(defs) = defs.as_mut()
        && !rewrite_refs(defs)
    {
        return None;
    }
    // The rewritten `#/$defs/Name` refs must find their targets at the root.
    if let (Value::Object(map), Some(Value::Object(defs_map))) = (&mut schema, defs) {
        match map.get_mut("$defs") {
            Some(Value::Object(existing)) => {
                for (k, v) in defs_map {
                    existing.entry(k).or_insert(v);
                }
            }
            _ => {
                map.insert("$defs".into(), Value::Object(defs_map));
            }
        }
    }
    let Ok(body) = serde_json::from_slice::<Value>(view.body) else {
        return None;
    };
    let Ok(validator) = jsonschema::validator_for(&schema) else {
        return None;
    };
    let pointer = |e: &jsonschema::ValidationError<'_>| {
        let at = e.instance_path().as_str();
        if at.is_empty() {
            "/".to_string()
        } else {
            at.to_string()
        }
    };
    Some(match validator.validate(&body) {
        Ok(()) => AssertResult {
            label: "schema".into(),
            pass: true,
            actual: String::new(),
        },
        Err(e) => AssertResult {
            label: "schema".into(),
            pass: false,
            actual: format!("{}: {e}", pointer(&e)),
        },
    })
}

/// The response entry of a status code: the exact code, then its class
/// (`2XX`), then `default`.
fn pick_code(responses: &Value, status: u16) -> Option<&Value> {
    let obj = responses.as_object()?;
    let exact = status.to_string();
    let class = format!("{}XX", status / 100);
    for key in [exact.as_str(), class.as_str(), "default"] {
        if let Some(r) = obj.get(key) {
            return Some(r);
        }
    }
    None
}

/// The media type entry of a response: the Content-Type without parameters,
/// then `*/*`.
fn pick_media<'a>(content: &'a Value, content_type: Option<&str>) -> Option<&'a Value> {
    let obj = content.as_object()?;
    if let Some(ct) = content_type.filter(|c| !c.is_empty())
        && let Some((_, media)) = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(ct))
    {
        return Some(media);
    }
    obj.get("*/*")
}

/// Turns OpenAPI 3.0 schema keywords into JSON Schema 2020-12: `nullable`
/// joins `type`, and the boolean `exclusive*` forms become the numeric ones.
pub fn to_2020_12(v: &mut Value) {
    match v {
        Value::Object(map) => {
            let nullable = matches!(map.get("nullable"), Some(Value::Bool(true)));
            if map.contains_key("nullable") {
                map.remove("nullable");
                if nullable && let Some(t) = map.get("type").cloned() {
                    let types = match t {
                        Value::String(t) => vec![Value::String(t), Value::String("null".into())],
                        // A list of types gains `null` once.
                        Value::Array(mut types) => {
                            let null = Value::String("null".into());
                            if !types.contains(&null) {
                                types.push(null);
                            }
                            types
                        }
                        _ => Vec::new(),
                    };
                    if !types.is_empty() {
                        map.insert("type".into(), Value::Array(types));
                    }
                }
            }
            for (keyword, base) in [
                ("exclusiveMinimum", "minimum"),
                ("exclusiveMaximum", "maximum"),
            ] {
                match map.get(keyword) {
                    Some(Value::Bool(true)) => {
                        // The numeric form replaces the plain bound.
                        let bound = map.get(base).cloned();
                        map.remove(keyword);
                        if let Some(b) = bound {
                            map.remove(base);
                            map.insert(keyword.into(), b);
                        }
                    }
                    Some(Value::Bool(false)) => {
                        map.remove(keyword);
                    }
                    _ => {}
                }
            }
            for value in map.values_mut() {
                to_2020_12(value);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(to_2020_12),
        _ => {}
    }
}

/// Rewrites the local refs of the spec to the extracted `$defs` root, and
/// reports whether a ref points outside the document.
fn rewrite_refs(v: &mut Value) -> bool {
    match v {
        Value::Object(map) => {
            if let Some(Value::String(r)) = map.get_mut("$ref") {
                if let Some(name) = r.strip_prefix("#/components/schemas/") {
                    *r = format!("#/$defs/{name}");
                } else if !r.starts_with("#/") {
                    return false;
                }
            }
            map.values_mut().all(rewrite_refs)
        }
        Value::Array(items) => items.iter_mut().all(rewrite_refs),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view<'a>(status: u16, headers: &'a [(String, String)], body: &'a [u8]) -> ResponseView<'a> {
        ResponseView {
            status,
            headers,
            body,
            timing: &[],
        }
    }

    #[test]
    fn nullable_joins_type() {
        let mut v = serde_json::json!({"type": "string", "nullable": true});
        to_2020_12(&mut v);
        assert_eq!(v, serde_json::json!({"type": ["string", "null"]}));
        // Without `type` there is nothing to join: JSON Schema accepts null.
        let mut v = serde_json::json!({"enum": ["a", null], "nullable": true});
        to_2020_12(&mut v);
        assert_eq!(v, serde_json::json!({"enum": ["a", null]}));
    }

    #[test]
    fn nullable_adds_null_to_a_list_of_types() {
        let mut v = serde_json::json!({"type": ["string", "integer"], "nullable": true});
        to_2020_12(&mut v);
        assert_eq!(v["type"], serde_json::json!(["string", "integer", "null"]));
        let mut v = serde_json::json!({"type": ["string", "null"], "nullable": true});
        to_2020_12(&mut v);
        assert_eq!(v["type"], serde_json::json!(["string", "null"]));
    }

    #[test]
    fn boolean_exclusive_becomes_numeric() {
        let mut v = serde_json::json!({"minimum": 1, "exclusiveMinimum": true, "maximum": 9, "exclusiveMaximum": false});
        to_2020_12(&mut v);
        assert_eq!(v, serde_json::json!({"exclusiveMinimum": 1, "maximum": 9}));
    }

    #[test]
    fn transform_reaches_nested_schemas() {
        let mut v = serde_json::json!({
            "properties": {"a": {"items": {"type": "number", "nullable": true}}},
            "allOf": [{"type": "string", "nullable": false}]
        });
        to_2020_12(&mut v);
        assert_eq!(
            v,
            serde_json::json!({
                "properties": {"a": {"items": {"type": ["number", "null"]}}},
                "allOf": [{"type": "string"}]
            })
        );
    }

    #[test]
    fn refs_move_to_defs_and_externals_stop_the_check() {
        let mut v = serde_json::json!({
            "properties": {
                "a": {"$ref": "#/components/schemas/User"},
                "b": {"allOf": [{"$ref": "#/components/schemas/Tag"}]},
                "c": {"$ref": "#/definitions/Legacy"}
            }
        });
        assert!(rewrite_refs(&mut v));
        assert_eq!(
            v["properties"]["a"]["$ref"],
            serde_json::json!("#/$defs/User")
        );
        assert_eq!(
            v["properties"]["b"]["allOf"][0]["$ref"],
            serde_json::json!("#/$defs/Tag")
        );
        assert_eq!(
            v["properties"]["c"]["$ref"],
            serde_json::json!("#/definitions/Legacy")
        );
        let mut v = serde_json::json!({"$ref": "http://example.com/x.json"});
        assert!(!rewrite_refs(&mut v));
    }

    #[test]
    fn status_picks_exact_then_class_then_default() {
        let responses = serde_json::json!({
            "200": {"a": 1},
            "2XX": {"b": 2},
            "default": {"c": 3}
        });
        assert_eq!(pick_code(&responses, 200).unwrap()["a"], 1);
        assert_eq!(pick_code(&responses, 201).unwrap()["b"], 2);
        assert_eq!(pick_code(&responses, 500).unwrap()["c"], 3);
        assert!(pick_code(&serde_json::json!({"404": {}}), 500).is_none());
    }

    #[test]
    fn media_picks_content_type_then_wildcard() {
        let content = serde_json::json!({"application/json": {"s": 1}, "*/*": {"s": 2}});
        assert_eq!(
            pick_media(&content, Some("application/json")).unwrap()["s"],
            1
        );
        assert_eq!(pick_media(&content, Some("text/html")).unwrap()["s"], 2);
        assert!(
            pick_media(
                &serde_json::json!({"application/xml": {}}),
                Some("text/html")
            )
            .is_none()
        );
    }

    fn origin() -> Origin {
        Origin {
            file: "spec.yaml".into(),
            method: "GET".into(),
            path: "/items".into(),
            operation: Some("listItems".into()),
        }
    }

    fn spec(version: &str, id_type: &str) -> String {
        format!(
            r#"{version}
info:
  title: Demo
  version: "1"
servers:
  - url: http://x
paths:
  /items:
    get:
      operationId: listItems
      responses:
        "200":
          content:
            application/json:
              schema:
                type: object
                properties:
                  items:
                    type: array
                    items:
                      type: object
                      properties:
                        id:
                          type: {id_type}
"#
        )
    }

    #[test]
    fn valid_body_passes_and_invalid_names_the_pointer() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("spec.yaml"),
            spec("openapi: 3.0.0", "integer"),
        )
        .unwrap();
        let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
        let body = br#"{"items": [{"id": 1}, {"id": 2}]}"#;
        let r = response_check(Some(&origin()), dir.path(), &view(200, &headers, body)).unwrap();
        assert_eq!(r.label, "schema");
        assert!(r.pass);
        assert_eq!(r.actual, "");

        std::fs::write(
            dir.path().join("spec.yaml"),
            spec("openapi: 3.0.0", "string"),
        )
        .unwrap();
        let r = response_check(Some(&origin()), dir.path(), &view(200, &headers, body)).unwrap();
        assert!(!r.pass);
        assert!(r.actual.contains("/items/0/id"), "{}", r.actual);
        assert!(r.actual.contains("is not of type"), "{}", r.actual);
    }

    #[test]
    fn an_absolute_spec_path_validates() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let spec_path = outside.path().join("spec.yaml");
        std::fs::write(&spec_path, spec("openapi: 3.1.0", "integer")).unwrap();
        let o = Origin {
            file: spec_path.to_string_lossy().into_owned(),
            ..origin()
        };
        let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
        let body = br#"{"items": [{"id": 1}]}"#;
        let r = response_check(Some(&o), dir.path(), &view(200, &headers, body)).unwrap();
        assert!(r.pass);
    }

    #[test]
    fn openapi_31_validates_directly() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("spec.yaml"),
            spec("openapi: 3.1.0", "string"),
        )
        .unwrap();
        let headers = vec![("content-type".to_string(), "application/json".to_string())];
        let body = br#"{"items": [{"id": "a"}]}"#;
        let r = response_check(Some(&origin()), dir.path(), &view(200, &headers, body)).unwrap();
        assert!(r.pass);
    }

    #[test]
    fn class_response_and_default_catch_other_codes() {
        let dir = tempfile::tempdir().unwrap();
        let mut text = spec("openapi: 3.1.0", "string");
        text.push_str(
            "\n        \"4XX\":\n          content:\n            application/json:\n              schema:\n                type: object\n                required: [error]\n",
        );
        std::fs::write(dir.path().join("spec.yaml"), &text).unwrap();
        let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
        // The error response body: `{}` has no `error` property.
        let r =
            response_check(Some(&origin()), dir.path(), &view(404, &headers, br#"{}"#)).unwrap();
        assert!(!r.pass);
        assert!(r.actual.contains("required"), "{}", r.actual);
    }

    #[test]
    fn external_ref_and_swagger_do_not_check() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("spec.yaml"),
            spec("openapi: 3.1.0", "string")
                .replace("type: string", "$ref: 'http://example.com/common.json#/id'"),
        )
        .unwrap();
        let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
        let body = br#"{"items": [{"id": 1}]}"#;
        assert!(response_check(Some(&origin()), dir.path(), &view(200, &headers, body)).is_none());
        std::fs::write(
            dir.path().join("spec.yaml"),
            spec("swagger: \"2.0\"", "string"),
        )
        .unwrap();
        assert!(response_check(Some(&origin()), dir.path(), &view(200, &headers, body)).is_none());
    }

    #[test]
    fn non_json_body_and_missing_content_do_not_check() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("spec.yaml"),
            spec("openapi: 3.1.0", "string"),
        )
        .unwrap();
        let headers = vec![("Content-Type".to_string(), "text/html".to_string())];
        let body = b"<html></html>";
        assert!(response_check(Some(&origin()), dir.path(), &view(200, &headers, body)).is_none());
        // No entry for the status and no default: the check does not run.
        let no_content = Origin {
            path: "/missing".into(),
            ..origin()
        };
        assert!(
            response_check(Some(&no_content), dir.path(), &view(200, &headers, body)).is_none()
        );
    }

    #[test]
    fn no_origin_or_root_does_not_check() {
        let dir = tempfile::tempdir().unwrap();
        let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
        let body = br#"{"items": []}"#;
        assert!(response_check(None, dir.path(), &view(200, &headers, body)).is_none());
        let no_file = Origin {
            file: String::new(),
            ..origin()
        };
        assert!(response_check(Some(&no_file), dir.path(), &view(200, &headers, body)).is_none());
        let empty = Path::new("");
        assert!(response_check(Some(&origin()), empty, &view(200, &headers, body)).is_none());
    }
}
