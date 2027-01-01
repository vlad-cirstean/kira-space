//! The artifacts of a task: their bounds, the URL form that finds duplicates, and the block a
//! finishing reply appends.

use kira_agent_texts::Source;
use kira_agent_texts::registry::records::{CountVars, NoVars};
use kira_agent_texts::registry::{
    HEADLESS_ARTIFACTS_HEADER, HEADLESS_ARTIFACTS_MORE, HEADLESS_ARTIFACTS_UNAVAILABLE,
};
use kira_base::json::go_text;
use serde::Serialize;
use url::Url;

/// Limits shared by the tool, the task board and the window.
pub const MAX_ARTIFACTS_PER_CALL: usize = 20;
pub const MAX_ARTIFACTS_PER_TASK: usize = 200;
pub const MAX_ARTIFACT_TITLE_BYTES: usize = 200;
pub const MAX_ARTIFACT_URL_BYTES: usize = 2048;
pub const MAX_ARTIFACT_REF_BYTES: usize = 512;
/// How many artifacts a finishing reply lists.
const MAX_REPLY_ARTIFACTS: usize = 100;

/// The kinds an agent or the user may report, in the order messages show them; detected kinds
/// are never reported.
pub const REPORTABLE_KINDS: [&str; 5] = ["changeRequest", "issue", "deployment", "doc", "link"];

/// A reported artifact: a url (http or https) or a ref (file path, name), plus a title.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArtifactInput {
    pub kind: String,
    pub title: String,
    pub url: String,
    pub r#ref: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Artifact {
    pub kind: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub r#ref: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub repo: String,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ArtifactGap {
    pub source: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub repo: String,
}

/// `gaps` names the sources that failed, so the list is partial.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct TaskArtifacts {
    pub artifacts: Vec<Artifact>,
    pub gaps: Vec<ArtifactGap>,
}

/// `input` trimmed with its URL in stored form, or the rule it breaks. `kind_ok` says which
/// kinds this caller may report.
pub fn clean_artifact(
    input: &ArtifactInput,
    kind_ok: impl Fn(&str) -> bool,
) -> Result<ArtifactInput, String> {
    let mut out = ArtifactInput {
        kind: input.kind.trim().to_owned(),
        title: input.title.trim().to_owned(),
        url: input.url.trim().to_owned(),
        r#ref: input.r#ref.trim().to_owned(),
    };
    if !kind_ok(&out.kind) {
        let (last, rest) = REPORTABLE_KINDS.split_last().unwrap_or((&"", &[]));
        return Err(format!(
            "unknown kind {:?}; use {} or {last}.",
            out.kind,
            rest.join(", ")
        ));
    }
    if out.title.is_empty() {
        return Err("title must not be empty.".into());
    }
    let limits = [
        ("title", out.title.len(), MAX_ARTIFACT_TITLE_BYTES),
        ("url", out.url.len(), MAX_ARTIFACT_URL_BYTES),
        ("ref", out.r#ref.len(), MAX_ARTIFACT_REF_BYTES),
    ];
    if out.url.is_empty() && out.r#ref.is_empty() {
        return Err("give a url or a ref.".into());
    }
    for (field, len, max) in limits {
        if len > max {
            return Err(format!("{field} is too long: at most {max} bytes."));
        }
    }
    if !out.url.is_empty() {
        out.url = parse_link(&out.url)
            .map(|url| stored_form(&url))
            .ok_or_else(|| "url must be an absolute http or https address.".to_owned())?;
    }
    Ok(out)
}

/// The stored form of a link URL; text that does not parse as one is only trimmed.
pub fn normalize_artifact_url(raw: &str) -> String {
    let raw = raw.trim();
    parse_link(raw).map_or_else(
        || raw.trim_end_matches('/').to_owned(),
        |url| stored_form(&url),
    )
}

/// An `http` or `https` URL written with its `//`: the parser alone would accept `http:host`.
fn parse_link(raw: &str) -> Option<Url> {
    let (scheme, rest) = raw.split_once("://")?;
    let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    if !web || rest.starts_with(['/', '?', '#']) {
        return None;
    }
    Url::parse(raw).ok().filter(Url::has_host)
}

/// The form that finds duplicates: lower-case scheme and host, no fragment or trailing slash,
/// query kept.
fn stored_form(url: &Url) -> String {
    let mut out = url.clone();
    out.set_fragment(None);
    let path = url.path().trim_end_matches('/').to_owned();
    out.set_path(&path);
    let text = String::from(out);
    // An empty path is written as `/`.
    if !path.is_empty() {
        return text;
    }
    match text.find('?') {
        Some(at) => format!("{}{}", text[..at].trim_end_matches('/'), &text[at..]),
        None => text.trim_end_matches('/').to_owned(),
    }
}

/// The block of `list` a finishing reply appends; `None` stands for a listing that failed.
pub(crate) fn block(texts: &dyn Source, list: Option<TaskArtifacts>) -> String {
    let unavailable = || HEADLESS_ARTIFACTS_UNAVAILABLE.text(texts, &NoVars::default());
    let Some(mut list) = list else {
        return unavailable();
    };
    let more = list.artifacts.len().saturating_sub(MAX_REPLY_ARTIFACTS);
    list.artifacts.truncate(MAX_REPLY_ARTIFACTS);
    let Ok(body) = serde_json::to_value(&list) else {
        return unavailable();
    };
    let mut text = format!(
        "{}\n{}",
        HEADLESS_ARTIFACTS_HEADER.text(texts, &NoVars::default()),
        go_text(&body)
    );
    if more > 0 {
        let count = i64::try_from(more).unwrap_or(i64::MAX);
        text.push('\n');
        text.push_str(&HEADLESS_ARTIFACTS_MORE.text(texts, &CountVars { count }));
    }
    text
}
