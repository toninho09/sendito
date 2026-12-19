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
}
