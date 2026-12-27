//! Commit and ref search over what is loaded.

use std::collections::HashSet;
use std::ops::Range;

use fancy_regex::{Regex, RegexBuilder};
use kira_wire::porcelain::TagAnnotation;

use crate::store::CommitStore;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchScope {
    #[default]
    Commits,
    Refs,
    Both,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchQuery {
    pub text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub scope: SearchScope,
}

pub const MIN_SHA_PREFIX: usize = 4;
const MAX_SHA_PREFIX: usize = 40;

/// A compiled query.
#[derive(Clone, Debug)]
pub struct Pattern {
    regex: Regex,
}

impl Pattern {
    pub fn is_match(&self, text: &str) -> bool {
        self.regex.is_match(text).unwrap_or(false)
    }

    /// The matched ranges, left to right, empty matches left out.
    pub fn ranges(&self, text: &str) -> Vec<Range<usize>> {
        self.regex
            .find_iter(text)
            .map_while(Result::ok)
            .map(|m| m.range())
            .filter(|range| !range.is_empty())
            .collect()
    }
}

/// Runs of `text` with whether each one matched.
pub fn split_highlights<'a>(text: &'a str, pattern: &Pattern) -> Vec<(&'a str, bool)> {
    let mut runs = Vec::new();
    let mut last = 0;
    for range in pattern.ranges(text) {
        if range.start > last {
            runs.push((&text[last..range.start], false));
        }
        last = range.end;
        runs.push((&text[range], true));
    }
    if last < text.len() {
        runs.push((&text[last..], false));
    }
    runs
}

#[derive(Clone, Debug)]
pub struct Compiled {
    pub pattern: Pattern,
    pub sha_prefix: Option<String>,
}

#[derive(Clone, Debug)]
pub enum CompiledQuery {
    Empty,
    Invalid(String),
    Ok(Compiled),
}

pub fn compile_query(query: &SearchQuery) -> CompiledQuery {
    let text = &query.text;
    if text.is_empty() {
        return CompiledQuery::Empty;
    }
    let mut source = if query.regex {
        text.clone()
    } else {
        regex::escape(text)
    };
    if query.whole_word {
        source = format!("(?<![0-9A-Za-z_])(?:{source})(?![0-9A-Za-z_])");
    }
    match RegexBuilder::new(&source)
        .case_insensitive(!query.case_sensitive)
        .build()
    {
        Ok(regex) => {
            let hex = (MIN_SHA_PREFIX..=MAX_SHA_PREFIX).contains(&text.len())
                && text.bytes().all(|b| b.is_ascii_hexdigit());
            CompiledQuery::Ok(Compiled {
                pattern: Pattern { regex },
                sha_prefix: hex.then(|| text.to_ascii_lowercase()),
            })
        }
        Err(error) => {
            let message = error.to_string();
            let last = message.lines().last().unwrap_or_default();
            CompiledQuery::Invalid(last.strip_prefix("error: ").unwrap_or(last).to_owned())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchField {
    Subject,
    Body,
    AuthorName,
    AuthorEmail,
    CommitterName,
    CommitterEmail,
    Sha,
    RefName,
    TagAnnotation,
    ChangeRequestNumber,
    ChangeRequestTitle,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CommitFields<'a> {
    pub sha: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
    pub author_name: &'a str,
    pub author_email: &'a str,
    pub committer_name: &'a str,
    pub committer_email: &'a str,
}

pub fn match_commit_fields(fields: CommitFields<'_>, query: &Compiled) -> Vec<SearchField> {
    use SearchField as F;
    let test = |text: &str| query.pattern.is_match(text);
    let mut hits = Vec::new();
    if test(fields.subject) {
        hits.push(F::Subject);
    }
    if !fields.body.is_empty() && test(fields.body) {
        hits.push(F::Body);
    }
    for (text, field) in [
        (fields.author_name, F::AuthorName),
        (fields.author_email, F::AuthorEmail),
        (fields.committer_name, F::CommitterName),
        (fields.committer_email, F::CommitterEmail),
    ] {
        if test(text) {
            hits.push(field);
        }
    }
    let prefixed = query
        .sha_prefix
        .as_ref()
        .is_some_and(|prefix| fields.sha.to_ascii_lowercase().starts_with(prefix));
    if prefixed {
        hits.push(F::Sha);
    }
    hits
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub row: u32,
    pub fields: Vec<SearchField>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanResult {
    pub hits: Vec<Hit>,
    pub total: u32,
    pub truncated: bool,
    pub complete: bool,
    pub scanned_rows: u32,
}

/// Whether `sha` starts with the hex digits of `prefix`, an odd last one included.
fn has_prefix(sha: &[u8], prefix: &str) -> bool {
    prefix.len() <= sha.len() * 2
        && prefix.bytes().enumerate().all(|(i, digit)| {
            let nibble = if i % 2 == 0 {
                sha[i / 2] >> 4
            } else {
                sha[i / 2] & 0xf
            };
            (digit as char).to_digit(16) == Some(u32::from(nibble))
        })
}

/// Scans the loaded rows, keeping at most `limit` hits. `spent` ends the scan early; the caller
/// reads it off the executor clock.
pub fn search_loaded_commits(
    store: &CommitStore,
    query: &Compiled,
    limit: usize,
    mut spent: impl FnMut() -> bool,
) -> ScanResult {
    use SearchField as F;
    let matched: HashSet<u32> = store
        .strings()
        .enumerate()
        .filter(|(_, value)| query.pattern.is_match(value))
        .map(|(id, _)| id as u32)
        .collect();
    let mut result = ScanResult::default();
    let mut row = 0;
    while row < store.len() {
        if row % 1024 == 0 && spent() {
            break;
        }
        let mut fields: Vec<F> = [
            F::AuthorName,
            F::AuthorEmail,
            F::CommitterName,
            F::CommitterEmail,
        ]
        .into_iter()
        .zip(store.identity_ids(row))
        .filter(|(_, id)| matched.contains(id))
        .map(|(field, _)| field)
        .collect();
        if let Some(prefix) = &query.sha_prefix
            && has_prefix(store.sha_bytes(row), prefix)
        {
            fields.push(F::Sha);
        }
        if query.pattern.is_match(store.subject(row)) {
            fields.push(F::Subject);
        }
        if !fields.is_empty() {
            result.total += 1;
            if result.hits.len() < limit {
                result.hits.push(Hit { row, fields });
            }
        }
        row += 1;
    }
    result.truncated = result.total as usize > result.hits.len();
    result.complete = row >= store.len();
    result.scanned_rows = row;
    result
}

/// Matches a ref's name, its tag annotation and the change request on it.
pub fn match_ref(
    short_name: &str,
    annotation: Option<&TagAnnotation>,
    change_request: Option<(i64, &str)>,
    query: &Compiled,
) -> Vec<SearchField> {
    let test = |text: &str| query.pattern.is_match(text);
    let mut hits = Vec::new();
    if test(short_name) {
        hits.push(SearchField::RefName);
    }
    if annotation.is_some_and(|a| test(&a.subject) || (!a.body.is_empty() && test(&a.body))) {
        hits.push(SearchField::TagAnnotation);
    }
    if let Some((number, title)) = change_request {
        if test(&number.to_string()) || test(&format!("#{number}")) {
            hits.push(SearchField::ChangeRequestNumber);
        }
        if test(title) {
            hits.push(SearchField::ChangeRequestTitle);
        }
    }
    hits
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
