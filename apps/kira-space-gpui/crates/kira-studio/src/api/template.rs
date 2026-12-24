//! The renderer's half of substitution: plain values are filled here, secrets stay verbatim for
//! the backend. Kept equal to the Go resolver by one case file.

use std::collections::{HashMap, HashSet};

use base64::Engine as _;
use base64::alphabet;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};

use super::reference::{ReferenceKind, Transform, classify, spans};

/// What a request reads: plain values by name, and the names of secrets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Values {
    pub plain: HashMap<String, String>,
    pub secrets: HashSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub name: String,
    pub kind: ReferenceKind,
    pub pipeline: Vec<Transform>,
}

/// Generates a dynamic value; `None` for a name the catalog lacks.
pub type Generate<'a> = &'a mut dyn FnMut(&str) -> Option<String>;

/// Encodes as `encodeURIComponent` does.
pub fn encode_component(text: &str) -> String {
    encode_with(text, "-_.!~*'()")
}

/// Go's `url.QueryEscape`: a space is `+`.
pub fn query_escape(text: &str) -> String {
    encode_with(text, "-_.~ ").replace(' ', "+")
}

fn encode_with(text: &str, safe: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || safe.as_bytes().contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `decodeURIComponent`; `None` on a malformed escape or invalid UTF-8.
pub fn decode_component(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
            continue;
        }
        let digit = |b: Option<u8>| b.and_then(|b| char::from(b).to_digit(16));
        let high = digit(bytes.next())?;
        let low = digit(bytes.next())?;
        out.push(u8::try_from(high * 16 + low).ok()?);
    }
    String::from_utf8(out).ok()
}

fn apply(transform: Transform, text: &str) -> Option<String> {
    Some(match transform {
        Transform::Base64 => STANDARD.encode(text),
        Transform::Base64Decode => String::from_utf8(decode_base64(text)?).ok()?,
        Transform::Upper => text.to_uppercase(),
        Transform::Lower => text.to_lowercase(),
        Transform::UrlEncode => query_escape(text),
        Transform::UrlDecode => decode_component(&text.replace('+', " "))?,
    })
}

/// The forgiving decode of `atob`: whitespace and canonical padding may be absent or present, any
/// other `=` fails.
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let clean: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let body = if clean.len().is_multiple_of(4) {
        clean
            .strip_suffix("==")
            .or_else(|| clean.strip_suffix('='))
            .unwrap_or(&clean)
    } else {
        &clean
    };
    let config = GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::RequireNone);
    GeneralPurpose::new(&alphabet::STANDARD, config)
        .decode(body)
        .ok()
}

/// `None` when a step fails: nothing is emitted half-transformed.
pub fn apply_pipeline(pipeline: &[Transform], text: &str) -> Option<String> {
    pipeline
        .iter()
        .try_fold(text.to_owned(), |value, t| apply(*t, &value))
}

/// Percent-encodes only what would break a URL's query or request line.
fn sanitize_url(span: &str) -> String {
    let mut out = String::with_capacity(span.len());
    for c in span.chars() {
        match c {
            ' ' | '\t' | '\r' | '\n' | '&' | '#' | '=' | '|' => {
                out.push_str(&format!("%{:02X}", u32::from(c)));
            }
            _ => out.push(c),
        }
    }
    out
}

/// Fills every `{{name}}` in `text`. One pass: a filled value is not read again, but a secret
/// named inside it is still reported. `url` sanitizes the spans left literal.
pub fn resolve(
    text: &str,
    values: &Values,
    mut generate: Option<Generate>,
    url: bool,
) -> (String, Vec<Reference>) {
    let mut refs = Vec::new();
    let mut out = String::with_capacity(text.len());
    for span in spans(text) {
        let raw = &text[span.range];
        let Some(parsed) = span.reference else {
            out.push_str(raw);
            continue;
        };
        let name = parsed.name;
        let pipeline = parsed.pipeline;
        let kind = classify(
            &name,
            values.plain.contains_key(&name),
            values.secrets.contains(&name),
        );
        let filled = match kind {
            ReferenceKind::Deferred => {
                refs.push(Reference {
                    name,
                    kind,
                    pipeline,
                });
                out.push_str(raw);
                continue;
            }
            ReferenceKind::Dynamic => generate
                .as_mut()
                .and_then(|g| g(&name))
                .map(|v| apply_pipeline(&pipeline, &v)),
            ReferenceKind::Resolved => values
                .plain
                .get(&name)
                .map(|v| apply_pipeline(&pipeline, v)),
            ReferenceKind::Unknown => None,
        };
        // A value that was generated or found is resolved; a failed transform makes it unknown.
        let reported = match (&filled, kind) {
            (Some(Some(_)), _) => ReferenceKind::Resolved,
            (None, ReferenceKind::Dynamic) => ReferenceKind::Dynamic,
            _ => ReferenceKind::Unknown,
        };
        let nested =
            (kind == ReferenceKind::Resolved && pipeline.is_empty() && !values.secrets.is_empty())
                .then(|| values.plain.get(&name))
                .flatten()
                .filter(|v| v.contains("{{"));
        refs.push(Reference {
            name: name.clone(),
            kind: reported,
            pipeline,
        });
        if let Some(value) = nested {
            let only_secrets = Values {
                plain: HashMap::new(),
                secrets: values.secrets.clone(),
            };
            let (_, inner) = resolve(value, &only_secrets, None, false);
            refs.extend(
                inner
                    .into_iter()
                    .filter(|r| r.kind == ReferenceKind::Deferred),
            );
        }
        match filled.flatten() {
            Some(value) => out.push_str(&value),
            None if url => out.push_str(&sanitize_url(raw)),
            None => out.push_str(raw),
        }
    }
    (out, refs)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    const CASES: &str =
        include_str!("../../../../../kira-space/internal/environments/testdata/substitution.json");

    fn kind(kind: ReferenceKind) -> &'static str {
        match kind {
            ReferenceKind::Resolved => "resolved",
            ReferenceKind::Deferred => "deferred",
            ReferenceKind::Dynamic => "dynamic",
            ReferenceKind::Unknown => "unknown",
        }
    }

    #[test]
    fn matches_the_case_file_the_backend_reads() {
        let cases: Vec<Value> = serde_json::from_str(CASES).expect("case file");
        assert!(!cases.is_empty());
        for case in cases {
            let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
            let values = Values {
                plain: case["values"]
                    .as_object()
                    .map(|o| o.iter().map(|(k, v)| (k.clone(), text(v))).collect())
                    .unwrap_or_default(),
                secrets: case["secrets"]
                    .as_array()
                    .map(|a| a.iter().map(text).collect())
                    .unwrap_or_default(),
            };
            let (out, refs) = resolve(&text(&case["template"]), &values, None, false);
            assert_eq!(out, text(&case["want"]), "{}", case["name"]);
            let got: Vec<(String, &str)> =
                refs.into_iter().map(|r| (r.name, kind(r.kind))).collect();
            let want: Vec<(String, &str)> = case["refs"]
                .as_array()
                .expect("refs")
                .iter()
                .map(|r| {
                    let kind = ["resolved", "deferred", "dynamic", "unknown"]
                        .into_iter()
                        .find(|k| r["kind"] == *k)
                        .expect("kind");
                    (text(&r["name"]), kind)
                })
                .collect();
            assert_eq!(got, want, "{}", case["name"]);
        }
    }

    #[test]
    fn an_unfilled_span_cannot_break_the_url() {
        let (out, _) = resolve(
            "https://x.test/?a={{base url}}&b=2",
            &Values::default(),
            None,
            true,
        );
        assert_eq!(out, "https://x.test/?a={{base%20url}}&b=2");
    }
}
