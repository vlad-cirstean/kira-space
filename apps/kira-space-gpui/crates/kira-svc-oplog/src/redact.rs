//! Masking by name and by URL shape, and the cuts of stored texts. Nothing here knows any value.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use kira_base::json::go_readable;
use regex::Regex;
use serde_json::value::RawValue;

const REDACTED: &str = "***";

static SECRET_KEY: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new("(?i)extraheader|password|token|secret|authorization|credential").ok()
});
/// Go's `\s` is ASCII space only.
static URL_USERINFO: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"([a-zA-Z][a-zA-Z0-9+.-]*://)[^/ \t\n\f\r@]+@").ok());

/// A pattern that did not build hides everything.
fn secret_key(name: &str) -> bool {
    SECRET_KEY
        .as_ref()
        .is_none_or(|pattern| pattern.is_match(name))
}

/// Masks URL credentials in free text.
pub fn redact_text(text: &str) -> String {
    if !text.contains("://") {
        return text.to_owned();
    }
    match URL_USERINFO.as_ref() {
        Some(pattern) => pattern
            .replace_all(text, format!("${{1}}{REDACTED}@").as_str())
            .into_owned(),
        None => REDACTED.to_owned(),
    }
}

/// Masks secrets in a git argv: URL userinfo, secret-keyed `-c` and `--config-env` values and
/// `--password=` flags.
pub fn redact_argv<S: AsRef<str>>(argv: &[S]) -> Vec<String> {
    let mut previous = "";
    argv.iter()
        .map(|arg| {
            let arg = arg.as_ref();
            let after_config = matches!(previous, "-c" | "--config-env");
            previous = arg;
            if after_config {
                redact_key_value(arg)
            } else if let Some(rest) = arg.strip_prefix("--config-env=") {
                format!("--config-env={}", redact_key_value(rest))
            } else if let Some(rest) = arg
                .strip_prefix("-c")
                .filter(|_| arg.len() > 2 && arg.contains('='))
            {
                format!("-c{}", redact_key_value(rest))
            } else if let Some((name, value)) =
                arg.split_once('=').filter(|_| arg.starts_with("--"))
            {
                if secret_key(name) {
                    format!("{name}={REDACTED}")
                } else {
                    format!("{name}={}", redact_text(value))
                }
            } else {
                redact_text(arg)
            }
        })
        .collect()
}

fn redact_key_value(pair: &str) -> String {
    match pair.split_once('=') {
        None => redact_text(pair),
        Some((key, _)) if secret_key(key) => format!("{key}={REDACTED}"),
        Some((key, value)) => format!("{key}={}", redact_text(value)),
    }
}

/// Renders JSON tool arguments for display: secret-keyed strings and URL credentials masked, `args`
/// through [`redact_argv`], cut to `max` bytes. Numbers keep their text; keys are sorted. A text
/// that cannot be decoded has keys nothing can check, so none of it is kept.
pub fn redact_json(raw: &[u8], max: usize) -> String {
    let readable = go_readable(raw);
    let mut values = serde_json::Deserializer::from_str(&readable).into_iter::<Box<RawValue>>();
    let rendered = match values.next() {
        Some(Ok(value)) => redact_value("", value.get()),
        None => Some(String::new()),
        Some(Err(_)) => None,
    };
    truncate_runes(&rendered.unwrap_or_else(|| REDACTED.to_owned()), max)
}

fn redact_value(key: &str, raw: &str) -> Option<String> {
    match raw.bytes().next()? {
        b'{' => {
            let object: BTreeMap<String, Box<RawValue>> = serde_json::from_str(raw).ok()?;
            let mut fields = Vec::with_capacity(object.len());
            for (name, value) in object {
                let value = if secret_key(&name) && value.get().starts_with('"') {
                    quoted(REDACTED)?
                } else {
                    redact_value(&name, value.get())?
                };
                fields.push(format!("{}:{value}", quoted(&name)?));
            }
            Some(format!("{{{}}}", fields.join(",")))
        }
        b'[' => {
            let items: Vec<Box<RawValue>> = serde_json::from_str(raw).ok()?;
            let argv: Option<Vec<String>> = (key == "args")
                .then(|| {
                    items
                        .iter()
                        .map(|item| serde_json::from_str(item.get()).ok())
                        .collect()
                })
                .flatten();
            let items: Option<Vec<String>> = match argv {
                Some(argv) => redact_argv(&argv).iter().map(|arg| quoted(arg)).collect(),
                None => items
                    .iter()
                    .map(|item| redact_value("", item.get()))
                    .collect(),
            };
            Some(format!("[{}]", items?.join(",")))
        }
        b'"' => {
            let text: String = serde_json::from_str(raw).ok()?;
            quoted(&redact_text(&text))
        }
        _ => Some(raw.to_owned()),
    }
}

/// A JSON string as Go writes it: HTML characters and line separators escaped.
fn quoted(text: &str) -> Option<String> {
    let plain = serde_json::to_string(text).ok()?;
    Some(
        plain
            .replace('<', r"\u003c")
            .replace('>', r"\u003e")
            .replace('&', r"\u0026")
            .replace('\u{2028}', r"\u2028")
            .replace('\u{2029}', r"\u2029"),
    )
}

/// Cuts to `max` bytes on a character boundary, plus an ellipsis.
pub(crate) fn truncate_runes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    format!("{}…", &text[..text.floor_char_boundary(max)])
}

/// Keeps the last `max` bytes on a character boundary.
pub(crate) fn tail(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    format!("…{}", &text[text.ceil_char_boundary(text.len() - max)..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argv_hides_keyed_values_and_url_credentials() {
        let given = [
            "-c",
            "http.extraheader=Authorization: bearer abc",
            "-chttp.proxy=http://u:pw@proxy:3128",
            "--config-env",
            "credential.helper=SECRET_ENV",
            "--password=hunter2",
            "--token",
            "keepsPositional",
            "clone",
            "https://user:tok@github.com/o/r.git",
            "plain",
        ];
        assert_eq!(
            redact_argv(&given),
            [
                "-c",
                "http.extraheader=***",
                "-chttp.proxy=http://***@proxy:3128",
                "--config-env",
                "credential.helper=***",
                "--password=***",
                "--token",
                "keepsPositional",
                "clone",
                "https://***@github.com/o/r.git",
                "plain",
            ]
        );
    }

    #[test]
    fn json_hides_secrets_and_keeps_numbers() {
        let raw = br#"{"token":"s3","n":5,"url":"https://a:b@h/x","args":["push","-c","x.password=p","https://u:p@h/r"],"nested":{"authorization":"Bearer z","list":["https://a:b@h","https://ghp_tok@github.com/o/r.git"]}}"#;
        let got = redact_json(raw, 4096);
        for leak in ["s3", "Bearer z", "a:b@", "u:p@", "ghp_tok", "x.password=p"] {
            assert!(!got.contains(leak), "leaked {leak} in {got}");
        }
        assert!(got.contains(r#""n":5"#), "{got}");
        let odd: [&[u8]; 3] = [
            br#"{"password":"hunter2","note":"\ud83d"}"#,
            b"{\"password\":\"hunter2\",\"note\":\"\xff\"}",
            br#"{"password":"hunter2""#,
        ];
        for raw in odd {
            let got = redact_json(raw, 4096);
            assert!(!got.contains("hunter2"), "{got}");
        }
        assert_eq!(
            redact_json(odd[0], 4096),
            "{\"note\":\"\u{fffd}\",\"password\":\"***\"}"
        );
        let cut = redact_json(r#"{"a":"ééééé"}"#.as_bytes(), 8);
        assert!(cut.ends_with('…'), "{cut}");
    }
}
