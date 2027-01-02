//! Commit and ref search over what is loaded.

use std::collections::HashSet;

pub use kira_file_search::{
    CommitFields, CommitPattern as Pattern, Compiled, CompiledQuery, SearchField,
    match_commit_fields,
};
use kira_file_search::{CommitQuery, compile_commit_query};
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

pub fn compile_query(query: &SearchQuery) -> CompiledQuery {
    compile_commit_query(CommitQuery {
        text: &query.text,
        case_sensitive: query.case_sensitive,
        whole_word: query.whole_word,
        regex: query.regex,
    })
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
