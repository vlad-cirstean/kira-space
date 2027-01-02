//! Hides credential-looking strings in the shown diff. The written bytes never pass through here.

use kira_base::credshape;
use kira_base::mask::Masker;
use serde_json::Value;

use crate::read::top_level;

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
    Masker::new(&secrets).mask(text).into_owned()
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
