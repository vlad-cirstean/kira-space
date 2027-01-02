//! Hides credential-looking strings in the shown diff. The written bytes never pass through here.

use kira_base::credshape;
use kira_base::json::go_text;
use serde_json::Value;

use crate::read::top_level;

const MASK: &str = "••••";
/// A shorter string hides nothing and would blank unrelated text.
const MIN_SECRET: usize = 6;

/// `text` with each credential masked; empty when it does not parse, so nothing unread is shown.
pub fn mask(text: &str) -> String {
    let Ok(keys) = top_level(text, &[]) else {
        return String::new();
    };
    let keys: Vec<&str> = keys.others.iter().map(String::as_str).collect();
    let Ok(top) = top_level(text, &keys) else {
        return String::new();
    };
    let mut secrets = Vec::new();
    for (key, raw) in &top.found {
        let Ok(value) = serde_json::from_str(raw) else {
            return String::new();
        };
        collect(key, &value, &mut secrets);
    }
    // Longest first, so a secret inside another does not cut it.
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    let mut out = text.to_owned();
    for secret in &secrets {
        out = out.replace(secret, MASK);
        // The forms the string can have between quotes.
        let value = Value::String(secret.clone());
        for quoted in [value.to_string(), go_text(&value)] {
            out = out.replace(&quoted[1..quoted.len() - 1], MASK);
        }
    }
    out
}

/// The strings under `key` that are named or shaped like a credential; a reference is none.
fn collect(key: &str, value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                collect(key, value, out);
            }
        }
        Value::Array(items) => {
            for value in items {
                collect(key, value, out);
            }
        }
        Value::String(text)
            if text.len() >= MIN_SECRET
                && !text.contains("${")
                && !text.contains("{env:")
                && (credshape::value(text) || credshape::name(key))
                && !out.contains(text) =>
        {
            out.push(text.clone());
        }
        _ => {}
    }
}
