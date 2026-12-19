//! Watch conditions written as one assertion, or `changed`.

use crate::model::{AssertOp, Assertion, Source};
use crate::script::{ResponseView, eval_assertion};
use crate::vars::Scope;

/// A condition that can be evaluated against a response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    /// The response differs from the previous response.
    Changed,
    /// One assertion in the same grammar as the Scripts tab.
    Assert(Assertion),
}

impl Condition {
    /// True when the condition matches `view`. `changed` tells whether this
    /// response differs from the previous one.
    pub fn matches(&self, view: &ResponseView<'_>, changed: bool) -> Result<bool, String> {
        match self {
            Condition::Changed => Ok(changed),
            Condition::Assert(a) => {
                let scope = Scope::default();
                eval_assertion(a, view, &scope)
                    .map_err(|e| format!("{}: {e}", crate::script::describe(a)))
            }
        }
    }
}

/// Parses one condition:
///
/// * `changed`
/// * `source [expr] op [value]` using the assertion sources and operators.
pub fn parse_when(text: &str) -> Result<Condition, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("empty condition".into());
    }
    if text.eq_ignore_ascii_case("changed") {
        return Ok(Condition::Changed);
    }
    let tokens = tokens(text)?;
    let Some(first) = tokens.first() else {
        return Err("empty condition".into());
    };
    let source = Source::parse(&first.to_ascii_lowercase())
        .ok_or_else(|| format!("unknown condition source '{first}'"))?;
    let mut rest = &tokens[1..];
    let mut expr = String::new();
    let needs_expr = matches!(
        source,
        Source::Body | Source::Header | Source::XPath | Source::Regex | Source::Cookie
    );
    let has_expr = if needs_expr {
        true
    } else {
        rest.first().is_some_and(|t| AssertOp::parse(t).is_none())
    };
    if has_expr {
        if rest.is_empty() {
            return Err(format!("{} needs an expression", source.as_str()));
        }
        expr = rest[0].clone();
        rest = &rest[1..];
    }
    let Some(op_tok) = rest.first() else {
        return Err(format!("{} needs an operator", source.as_str()));
    };
    let op =
        AssertOp::parse(op_tok).ok_or_else(|| format!("unknown assertion operator '{op_tok}'"))?;
    rest = &rest[1..];
    let value = if op.takes_value() {
        if rest.is_empty() {
            return Err(format!("operator '{}' needs a value", op.as_str()));
        }
        rest.join(" ")
    } else {
        if !rest.is_empty() {
            return Err(format!("operator '{}' takes no value", op.as_str()));
        }
        String::new()
    };
    Ok(Condition::Assert(Assertion {
        source,
        expr,
        op,
        value,
    }))
}

fn tokens(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in text.chars() {
        if escaped {
            cur.push(c);
            escaped = false;
            continue;
        }
        if c == '\\' && quote != Some('\'') {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                cur.push(c);
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if let Some(q) = quote {
        return Err(format!("unterminated {q} quote"));
    }
    if escaped {
        return Err("a trailing backslash has nothing to escape".into());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    #[test]
    fn parses_the_assertion_grammar() {
        assert_eq!(
            parse_when("status eq 200").unwrap(),
            Condition::Assert(Assertion {
                source: Source::Status,
                expr: String::new(),
                op: AssertOp::Eq,
                value: "200".into(),
            })
        );
        assert_eq!(
            parse_when("jsonpath '$.state' eq done").unwrap(),
            Condition::Assert(Assertion {
                source: Source::Body,
                expr: "$.state".into(),
                op: AssertOp::Eq,
                value: "done".into(),
            })
        );
        assert_eq!(
            parse_when("header X-Token contains abc").unwrap(),
            Condition::Assert(Assertion {
                source: Source::Header,
                expr: "X-Token".into(),
                op: AssertOp::Contains,
                value: "abc".into(),
            })
        );
        assert_eq!(parse_when("changed").unwrap(), Condition::Changed);
    }

    #[test]
    fn evaluates_a_status_condition() {
        let view = ResponseView {
            status: 201,
            headers: &[],
            body: b"{}",
            timing: &[],
        };
        assert!(
            parse_when("status eq 201")
                .unwrap()
                .matches(&view, false)
                .unwrap()
        );
        assert!(
            !parse_when("status eq 200")
                .unwrap()
                .matches(&view, false)
                .unwrap()
        );
        assert!(parse_when("changed").unwrap().matches(&view, true).unwrap());
    }

    #[test]
    fn rejects_bad_conditions() {
        assert!(parse_when("").is_err());
        assert!(parse_when("status").is_err());
        assert!(parse_when("status nope 200").is_err());
        assert!(parse_when("jsonpath").is_err());
        assert!(parse_when("status eq").is_err());
    }
}
