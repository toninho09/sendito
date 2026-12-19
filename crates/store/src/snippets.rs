//! Snippet files and numbered fields.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::collection::META_DIR;

pub struct Snippet {
    pub name: String,
    pub lang: String,
    pub body: String,
}

pub fn dirs(global_config: Option<&Path>, root: &Path) -> Vec<PathBuf> {
    global_config
        .and_then(Path::parent)
        .into_iter()
        .map(|dir| dir.join("snippets"))
        .chain([root.join(META_DIR).join("snippets")])
        .collect()
}

pub fn load(dirs: &[PathBuf]) -> (Vec<Snippet>, Vec<String>) {
    let mut snippets = BTreeMap::new();
    let mut warnings = Vec::new();
    for dir in dirs {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                warnings.push(format!("Cannot read snippets: {e}"));
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some((name, lang)) = path
                .file_stem()
                .and_then(|n| n.to_str())
                .zip(path.extension().and_then(|ext| ext.to_str()))
            else {
                continue;
            };
            if name.starts_with('.') || !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            match std::fs::read_to_string(&path) {
                Ok(body) => {
                    snippets.insert(
                        (name.to_string(), lang.to_string()),
                        Snippet {
                            name: name.to_string(),
                            lang: lang.to_string(),
                            body,
                        },
                    );
                }
                Err(e) => warnings.push(format!("Cannot read snippet {name}.{lang}: {e}")),
            }
        }
    }
    (snippets.into_values().collect(), warnings)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Segment<'a> {
    Text(&'a str),
    Field { n: u32, default: &'a str },
}

pub fn parse(mut body: &str) -> Result<Vec<Segment<'_>>, String> {
    let mut out = Vec::new();
    while let Some(pos) = body.find('$') {
        let (text, rest) = body.split_at(pos);
        if !text.is_empty() {
            out.push(Segment::Text(text));
        }
        let suffix = &rest[1..];
        let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
        let bracketed = suffix.strip_prefix('{').filter(|s| digits(s) > 0);
        if let Some(inner) = bracketed {
            let end = inner
                .find('}')
                .ok_or("Snippet field needs a closing brace.")?;
            let field = &inner[..end];
            let (n, default) = field.split_once(':').unwrap_or((field, ""));
            let n = n.parse().map_err(|_| "Invalid snippet field number.")?;
            out.push(Segment::Field { n, default });
            body = &inner[end + 1..];
        } else if digits(suffix) > 0 {
            let (n, rest) = suffix.split_at(digits(suffix));
            let n = n.parse().map_err(|_| "Invalid snippet field number.")?;
            out.push(Segment::Field { n, default: "" });
            body = rest;
        } else {
            out.push(Segment::Text(&rest[..1]));
            body = suffix;
        }
    }
    if !body.is_empty() {
        out.push(Segment::Text(body));
    }
    Ok(out)
}

/// Where a new snippet is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnippetScope {
    Project,
    Global,
}

fn valid_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("snippet name is empty".into());
    }
    if name.len() > 200 {
        return Err("snippet name is too long".into());
    }
    if name.starts_with('.') || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("snippet name cannot start with '.' or contain /, \\ or ..".into());
    }
    if name.chars().any(|c| c.is_control()) {
        return Err("snippet name has a control character".into());
    }
    Ok(())
}

fn valid_lang(lang: &str) -> Result<String, String> {
    let lang = lang.trim().to_ascii_lowercase();
    if lang.is_empty() {
        return Err("snippet language is empty".into());
    }
    if !lang
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("snippet language must use letters, digits, _ or -".into());
    }
    Ok(lang)
}

/// Writes a new snippet file. Existing files are refused.
pub fn save(
    global_config: Option<&Path>,
    root: &Path,
    scope: SnippetScope,
    name: &str,
    lang: &str,
    body: &str,
) -> Result<PathBuf, String> {
    let name = name.trim();
    valid_name(name)?;
    let lang = valid_lang(lang)?;
    let dir = match scope {
        SnippetScope::Project => root.join(META_DIR).join("snippets"),
        SnippetScope::Global => global_config
            .and_then(Path::parent)
            .map(|dir| dir.join("snippets"))
            .ok_or_else(|| "no global config directory".to_string())?,
    };
    let path = dir.join(format!("{name}.{lang}"));
    if path.exists() {
        return Err(format!("snippet {name}.{lang} already exists"));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let result = crate::fsio::with_dir_lock(&dir, || {
        if path.exists() {
            return Err(crate::StoreError::Exists(path.clone()));
        }
        crate::fsio::write_atomic(&path, body.as_bytes())
    });
    match result {
        Ok(()) => Ok(path),
        Err(crate::StoreError::Exists(_)) => Err(format!("snippet {name}.{lang} already exists")),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numbered_fields_and_leaves_other_dollars() {
        assert_eq!(
            parse("$var = ${1:yes}; $2${0}").unwrap(),
            vec![
                Segment::Text("$"),
                Segment::Text("var = "),
                Segment::Field {
                    n: 1,
                    default: "yes"
                },
                Segment::Text("; "),
                Segment::Field { n: 2, default: "" },
                Segment::Field { n: 0, default: "" },
            ]
        );
        assert!(parse("${1:missing").is_err());
    }
    #[test]
    fn save_refuses_bad_names_and_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".sendito")).unwrap();
        let p = save(
            None,
            root,
            SnippetScope::Project,
            "my query",
            "JSON",
            "select 1",
        )
        .unwrap();
        assert!(p.ends_with(".sendito/snippets/my query.json"));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "select 1");
        assert!(save(None, root, SnippetScope::Project, "my query", "json", "x").is_err());
        assert!(save(None, root, SnippetScope::Global, "a", "json", "x").is_err());
        assert!(save(None, root, SnippetScope::Project, "../x", "json", "x").is_err());
        assert!(save(None, root, SnippetScope::Project, "x", "j/son", "x").is_err());
    }
}
