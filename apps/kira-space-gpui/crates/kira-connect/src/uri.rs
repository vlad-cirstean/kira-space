//! The URI of a fields-mode connection, without a password.

use std::fmt::Write as _;

use kira_wire::Json;
use kira_wire::model::ConnectionSummary;

/// The bytes `encodeURIComponent` leaves as they are.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a `String` cannot fail.
            write!(out, "%{byte:02X}").ok();
        }
    }
    out
}

pub(crate) fn format(record: &ConnectionSummary) -> String {
    let scheme = match record.kind.as_str() {
        "postgres" => "postgresql",
        kind => kind,
    };
    let mut uri = format!("{scheme}://");
    if let Some(user) = record.username.as_deref().filter(|u| !u.is_empty()) {
        uri.push_str(&encode(user));
        uri.push('@');
    }
    uri.push_str(record.host.as_deref().unwrap_or_default());
    if let Some(port) = record.port {
        write!(uri, ":{port}").ok();
    }
    if let Some(database) = record.database.as_deref().filter(|d| !d.is_empty()) {
        uri.push('/');
        uri.push_str(
            &database
                .split('/')
                .map(encode)
                .collect::<Vec<_>>()
                .join("/"),
        );
    }
    let params: Vec<String> = record
        .options
        .iter()
        .filter_map(|(key, value)| {
            let value = match value {
                Json::String(s) => s.clone(),
                Json::Number(n) => n.to_string(),
                Json::Bool(b) => b.to_string(),
                _ => return None,
            };
            Some(format!("{}={}", encode(key), encode(&value)))
        })
        .collect();
    if !params.is_empty() {
        uri.push('?');
        uri.push_str(&params.join("&"));
    }
    uri
}
