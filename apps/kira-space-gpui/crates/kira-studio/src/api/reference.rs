//! The `{{name}}` and `{{name | transform}}` grammar, the same scan the Go resolver runs.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transform {
    Base64,
    Base64Decode,
    Upper,
    Lower,
    UrlEncode,
    UrlDecode,
}

impl Transform {
    pub const ALL: [Self; 6] = [
        Self::Base64,
        Self::Base64Decode,
        Self::Upper,
        Self::Lower,
        Self::UrlEncode,
        Self::UrlDecode,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Base64 => "base64",
            Self::Base64Decode => "base64decode",
            Self::Upper => "upper",
            Self::Lower => "lower",
            Self::UrlEncode => "urlencode",
            Self::UrlDecode => "urldecode",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedReference {
    pub name: String,
    pub pipeline: Vec<Transform>,
}

impl ParsedReference {
    /// The span as the masking placeholder spells it, so `{{a|upper}}` and `{{ a | upper }}` match.
    pub fn normalized(&self) -> String {
        let mut out = format!("{{{{{}", self.name);
        for transform in &self.pipeline {
            out.push_str(" | ");
            out.push_str(transform.name());
        }
        out.push_str("}}");
        out
    }
}

/// Splits the trimmed text between the braces. Unless every later segment is a known transform, the
/// whole text is the name.
pub fn parse_reference(inner: &str) -> ParsedReference {
    let mut segments = inner.split('|').map(str::trim);
    let name = segments.next().unwrap_or_default();
    let pipeline: Option<Vec<Transform>> = segments.map(Transform::parse).collect();
    match pipeline {
        Some(pipeline) if !pipeline.is_empty() && !name.is_empty() => ParsedReference {
            name: name.to_owned(),
            pipeline,
        },
        _ => ParsedReference {
            name: inner.to_owned(),
            pipeline: Vec::new(),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceKind {
    Resolved,
    /// A secret: only the backend fills it.
    Deferred,
    Dynamic,
    Unknown,
}

pub fn is_dynamic(name: &str) -> bool {
    name.starts_with('$') || name.starts_with("fake.")
}

pub fn classify(name: &str, has_value: bool, is_secret: bool) -> ReferenceKind {
    if is_dynamic(name) {
        ReferenceKind::Dynamic
    } else if is_secret {
        ReferenceKind::Deferred
    } else if has_value {
        ReferenceKind::Resolved
    } else {
        ReferenceKind::Unknown
    }
}

/// A literal run or a whole `{{...}}`; `range` indexes the bytes of the scanned text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    /// `None` for literal text, an empty `{{}}` included.
    pub reference: Option<ParsedReference>,
}

/// Finds `{{`, then the next `}}`; no nesting, and an unterminated `{{` is literal.
pub fn spans(text: &str) -> Vec<Span> {
    let literal = |range| Span {
        range,
        reference: None,
    };
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let found = text[at..].find("{{").and_then(|open| {
            let open = at + open;
            let close = open + 2 + text[open + 2..].find("}}")?;
            Some((open, close))
        });
        let Some((open, close)) = found else {
            out.push(literal(at..text.len()));
            break;
        };
        if open > at {
            out.push(literal(at..open));
        }
        let inner = text[open + 2..close].trim();
        out.push(Span {
            range: open..close + 2,
            reference: (!inner.is_empty()).then(|| parse_reference(inner)),
        });
        at = close + 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(name: &str, pipeline: &[Transform]) -> ParsedReference {
        ParsedReference {
            name: name.to_owned(),
            pipeline: pipeline.to_vec(),
        }
    }

    #[test]
    fn a_pipeline_is_all_or_nothing() {
        use Transform::{Base64, Lower, Upper};
        assert_eq!(parse_reference("token"), parsed("token", &[]));
        assert_eq!(
            parse_reference("token | base64 | upper | lower"),
            parsed("token", &[Base64, Upper, Lower])
        );
        for inner in ["token | base46", "| upper", "token |   "] {
            assert_eq!(parse_reference(inner), parsed(inner, &[]));
        }
        for inner in ["token|upper", "token | upper", "token   |   upper"] {
            assert_eq!(parse_reference(inner).normalized(), "{{token | upper}}");
        }
    }

    #[test]
    fn spans_cover_the_text() {
        let read = |text: &'static str| -> Vec<(&'static str, Option<String>)> {
            spans(text)
                .into_iter()
                .map(|s| (&text[s.range], s.reference.map(|r| r.name)))
                .collect()
        };
        let name = |n: &str| Some(n.to_owned());
        assert_eq!(
            read("{{a}}{{b}}"),
            [("{{a}}", name("a")), ("{{b}}", name("b"))]
        );
        assert_eq!(read("before {{open"), [("before {{open", None)]);
        assert_eq!(read("x{{}}y"), [("x", None), ("{{}}", None), ("y", None)]);
        assert_eq!(
            read("{{a{{b}}}}"),
            [("{{a{{b}}", name("a{{b")), ("}}", None)]
        );
    }

    #[test]
    fn dynamic_beats_secret_beats_value() {
        assert_eq!(classify("$guid", true, true), ReferenceKind::Dynamic);
        assert_eq!(classify("token", true, true), ReferenceKind::Deferred);
        assert_eq!(classify("host", true, false), ReferenceKind::Resolved);
        assert_eq!(classify("nope", false, false), ReferenceKind::Unknown);
    }
}
