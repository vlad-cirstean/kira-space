//! A request as HTTP/1.1 text: what the raw editor shows and what it reads back.

use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{studio, workbench};
use kira_studio::api::HTTP_METHODS;
use kira_studio::api::headers::explicit_content_type;
use kira_studio::api::request::{BodyMode, HttpState, Row, default_content_type};
use kira_studio::api::template::query_escape;
use kira_wire::model::ResponseHistoryRequest;
use kira_wire::model::SavedHeader;

use crate::curl::{CurlWarning, WarningKind};

/// Whether a body mode has a text form.
pub(crate) fn editable(mode: BodyMode) -> bool {
    !matches!(mode, BodyMode::Formdata | BodyMode::File)
}

fn emitted(row: &Row) -> bool {
    row.enabled && !row.name.trim().is_empty()
}

fn form_text<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    pairs
        .map(|(name, value)| format!("{}={}", query_escape(name), query_escape(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn assemble(
    mut lines: Vec<String>,
    mode: BodyMode,
    typed: bool,
    language: &str,
    body: &str,
) -> String {
    let content_type = default_content_type(mode, language);
    if mode != BodyMode::None && !content_type.is_empty() && !typed {
        lines.push(format!("Content-Type: {content_type}"));
    }
    format!("{}\n\n{body}", lines.join("\n"))
}

fn is_content_type(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case("content-type")
}

/// The editor's text for a tab, before substitution: `{{name}}` stays.
pub(crate) fn generate(state: &HttpState) -> String {
    let mut lines = vec![format!("{} {} HTTP/1.1", state.method, state.url)];
    let rows = state.headers.iter().filter(|h| emitted(h));
    lines.extend(rows.map(|h| format!("{}: {}", h.name, h.value)));
    let typed = state
        .headers
        .iter()
        .any(|h| h.enabled && is_content_type(&h.name));
    let body = match state.body_mode {
        BodyMode::Raw => state.body.clone(),
        BodyMode::Code => state.code.clone(),
        BodyMode::Urlencoded => form_text(
            state
                .url_encoded
                .iter()
                .filter(|f| emitted(f))
                .map(|f| (f.name.as_str(), f.value.as_str())),
        ),
        _ => String::new(),
    };
    assemble(lines, state.body_mode, typed, &state.code_language, &body)
}

/// A stored entry's request, already as sent; `formdata` and `file` are never stored.
pub(crate) fn generate_stored(request: &ResponseHistoryRequest) -> String {
    let mut lines = vec![format!("{} {} HTTP/1.1", request.method, request.url)];
    lines.extend(
        request
            .headers
            .iter()
            .map(|h| format!("{}: {}", h.name, h.value)),
    );
    let body = &request.body;
    let mode: BodyMode = BodyMode::parse(&body.mode);
    let typed = request.headers.iter().any(|h| is_content_type(&h.name));
    let text = match mode {
        BodyMode::Raw => body.raw.clone(),
        BodyMode::Code => body.code.clone(),
        BodyMode::Urlencoded => form_text(
            body.url_encoded
                .iter()
                .map(|f| (f.name.as_str(), f.value.as_str())),
        ),
        _ => String::new(),
    };
    assemble(lines, mode, typed, &body.code_language, &text)
}

/// Why text is not a request.
#[derive(Debug)]
pub(crate) struct ParseError {
    pub message: Message,
    pub params: Vec<(&'static str, Arg)>,
}

fn fail(message: Message, params: Vec<(&'static str, Arg)>) -> ParseError {
    ParseError { message, params }
}

/// Only what HTTP text can express; every other buffer of the tab stays.
pub(crate) struct Parsed {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<SavedHeader>,
    pub body_mode: BodyMode,
    pub body: String,
    pub code: String,
    pub code_language: &'static str,
    pub warnings: Vec<CurlWarning>,
}

/// Narrower than the curl import's table: form bodies land in `raw`.
fn code_language(content_type: &str) -> Option<&'static str> {
    let kind = content_type.split(';').next().unwrap_or_default();
    match kind.trim().to_ascii_lowercase().as_str() {
        "application/json" => Some("json"),
        "application/xml" | "text/xml" => Some("xml"),
        "text/html" => Some("html"),
        "application/javascript" => Some("javascript"),
        _ => None,
    }
}

/// A path joins the tab's origin; anything else replaces the URL, `{{base}}/...` included.
fn target_url(current: &str, target: &str) -> String {
    if target.starts_with('/')
        && let Ok(current) = url::Url::parse(current)
        && current.origin().is_tuple()
    {
        return current.origin().ascii_serialization() + target;
    }
    target.to_owned()
}

/// The target without a trailing `HTTP/x[.y]`.
fn without_version(rest: &str) -> &str {
    let Some((target, version)) = rest.rsplit_once(char::is_whitespace) else {
        return rest;
    };
    let digits = version.strip_prefix("HTTP/").map(str::as_bytes);
    let versioned = matches!(digits, Some([a]) if a.is_ascii_digit())
        || matches!(digits, Some([a, b'.', b]) if a.is_ascii_digit() && b.is_ascii_digit());
    let target = target.trim_end();
    if versioned && !target.contains(char::is_whitespace) {
        target
    } else {
        rest
    }
}

fn warning(kind: WarningKind, message: Message, line: &str, header: &str) -> CurlWarning {
    CurlWarning {
        kind,
        message,
        params: vec![("line", line.into()), ("header", header.into())],
    }
}

/// Reads HTTP/1.1 text: headers keep case and order, the body is everything after the first blank
/// line, `Content-Length` is dropped because the backend computes it.
pub(crate) fn parse(text: &str, current_url: &str) -> Result<Parsed, ParseError> {
    let lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let Some((method, rest)) = lines[0].split_once(' ') else {
        return Err(fail(studio::HTTP_EDIT_RAW_PARSE_NO_SPACE_ERROR, Vec::new()));
    };
    let Some(method) = HTTP_METHODS.into_iter().find(|m| *m == method) else {
        return Err(fail(
            studio::HTTP_EDIT_RAW_PARSE_UNKNOWN_METHOD_ERROR,
            vec![
                ("method", method.into()),
                ("methods", HTTP_METHODS.join(", ").as_str().into()),
            ],
        ));
    };
    let target = without_version(rest.trim());
    if target.is_empty() {
        return Err(fail(
            studio::HTTP_EDIT_RAW_PARSE_NO_TARGET_ERROR,
            Vec::new(),
        ));
    }

    let mut headers = Vec::new();
    let mut warnings = Vec::new();
    let mut body_from = lines.len();
    for (at, line) in lines.iter().enumerate().skip(1) {
        let number = at as i64 + 1;
        if line.is_empty() {
            body_from = at + 1;
            break;
        }
        if line.starts_with([' ', '\t']) {
            return Err(fail(
                studio::HTTP_EDIT_RAW_PARSE_FOLDED_ERROR,
                vec![("line", number.into())],
            ));
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(fail(
                studio::HTTP_EDIT_RAW_PARSE_NO_COLON_ERROR,
                vec![("line", number.into()), ("text", (*line).into())],
            ));
        };
        let value = value.strip_prefix(' ').unwrap_or(value);
        let lowered = name.trim().to_ascii_lowercase();
        if lowered == "content-length" {
            warnings.push(warning(
                WarningKind::ContentLengthDropped,
                workbench::API_IMPORT_CONTENT_LENGTH_DROPPED_BODY,
                line,
                "Content-Length",
            ));
            continue;
        }
        if lowered == "transfer-encoding" && value.trim().eq_ignore_ascii_case("chunked") {
            warnings.push(warning(
                WarningKind::ChunkedTransferEncoding,
                workbench::API_IMPORT_CHUNKED_KEPT_BODY,
                line,
                "Content-Length",
            ));
        }
        headers.push(SavedHeader {
            name: name.to_owned(),
            value: value.to_owned(),
            enabled: true,
            description: String::new(),
        });
    }

    let text = lines
        .get(body_from..)
        .map_or_else(String::new, |l| l.join("\n"));
    let mut parsed = Parsed {
        method,
        url: target_url(current_url, target),
        headers,
        body_mode: BodyMode::None,
        body: String::new(),
        code: String::new(),
        code_language: "json",
        warnings,
    };
    if !text.is_empty() {
        match explicit_content_type(&parsed.headers).and_then(code_language) {
            Some(language) => {
                parsed.body_mode = BodyMode::Code;
                parsed.code_language = language;
                parsed.code = text;
            }
            None => {
                parsed.body_mode = BodyMode::Raw;
                parsed.body = text;
            }
        }
    }
    Ok(parsed)
}

/// Puts parsed rows back onto the tab's: the editor shows only enabled, named rows without
/// descriptions, so applying its text as is would drop the rest. An unedited apply changes nothing.
pub(crate) fn merge_headers(original: &[Row], parsed: &[SavedHeader]) -> Vec<Row> {
    let mut used = vec![false; original.len()];
    // For each result row, the original it stands for.
    let mut result: Vec<(Option<usize>, Row)> = parsed
        .iter()
        .map(|h| {
            let mut row = Row {
                name: h.name.clone(),
                value: h.value.clone(),
                enabled: h.enabled,
                description: h.description.clone(),
            };
            let found = original.iter().enumerate().position(|(at, o)| {
                !used[at] && emitted(o) && o.name == row.name && o.value == row.value
            });
            if let Some(at) = found {
                used[at] = true;
                row.description.clone_from(&original[at].description);
            }
            (found, row)
        })
        .collect();
    let mut anchor: Option<usize> = None;
    for (at, row) in original.iter().enumerate() {
        if emitted(row) {
            if used[at] {
                anchor = Some(at);
            }
            continue;
        }
        let after = anchor.and_then(|a| result.iter().position(|(o, _)| *o == Some(a)));
        result.insert(after.map_or(0, |p| p + 1), (Some(at), row.clone()));
        anchor = Some(at);
    }
    result.into_iter().map(|(_, row)| row).collect()
}

#[cfg(test)]
mod tests;
