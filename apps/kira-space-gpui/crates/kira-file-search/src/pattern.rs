//! A query as a matcher, for file search and, further down, for commits: history search and the
//! search over loaded commits share that one, with lookaround and back references. `translate`
//! gives each the dialect it reads.

use std::ops::Range;

use memchr::memmem::Finder;
use regex::bytes::{Regex, RegexBuilder};

use crate::query::{Query, SearchError};
use crate::{translate, utf16};

/// Each reader clones it: one shared `Regex` makes the readers wait on its scratch space.
#[derive(Clone)]
pub(crate) enum Pattern {
    /// A case-sensitive plain query.
    Literal(Box<Finder<'static>>),
    Regex(Box<Regex>),
}

impl Pattern {
    pub(crate) fn new(query: &Query) -> Result<Self, SearchError> {
        if query.query.is_empty() {
            return Err(SearchError::EmptyQuery);
        }
        if !query.regex && !query.whole_word && query.case_sensitive {
            let finder = Finder::new(query.query.as_bytes()).into_owned();
            return Ok(Self::Literal(Box::new(finder)));
        }
        let mut pattern = if query.regex {
            translate::go(&query.query)?
        } else {
            regex::escape(&query.query)
        };
        if query.whole_word {
            pattern = format!(r"(?-u:\b)(?:{pattern})(?-u:\b)");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!query.case_sensitive)
            .build()
            .map(|regex| Self::Regex(Box::new(regex)))
            .map_err(|error| SearchError::Pattern(error.to_string()))
    }

    /// Up to `max` matches of one line as byte ranges, in order, none overlapping.
    pub(crate) fn on_line(&self, line: &[u8], max: usize) -> Vec<(usize, usize)> {
        match self {
            Self::Literal(finder) => {
                let length = finder.needle().len();
                finder
                    .find_iter(line)
                    .take(max)
                    .map(|start| (start, start + length))
                    .collect()
            }
            Self::Regex(regex) => {
                let text = utf16::lossy(line);
                let mut found = regex
                    .find_iter(text.as_bytes())
                    .map(|m| (m.start(), m.end()))
                    // An empty match may fall inside a character.
                    .filter(|&(start, _)| text.is_char_boundary(start))
                    .take(max)
                    .collect::<Vec<_>>();
                if text.len() != line.len() {
                    map_back(line, &mut found);
                }
                found
            }
        }
    }
}

/// Offsets in the lossy text as offsets in `line`; they ascend and sit on character edges.
fn map_back(line: &[u8], found: &mut [(usize, usize)]) {
    // Lossy and original length of every character or invalid byte, in order.
    let mut steps = line.utf8_chunks().flat_map(|chunk| {
        let valid = chunk.valid().chars().map(|c| (c.len_utf8(), c.len_utf8()));
        let bad = chunk
            .invalid()
            .iter()
            .map(|_| (char::REPLACEMENT_CHARACTER.len_utf8(), 1));
        valid.chain(bad)
    });
    let (mut lossy, mut real) = (0, 0);
    let mut back = |offset: usize| {
        while lossy < offset {
            let Some((wide, narrow)) = steps.next() else {
                break;
            };
            lossy += wide;
            real += narrow;
        }
        real
    };
    for (start, end) in found {
        *start = back(*start);
        *end = back(*end);
    }
}

const MIN_SHA_PREFIX: usize = 4;
const MAX_SHA_PREFIX: usize = 40;

/// A commit query as the user typed it.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommitQuery<'a> {
    pub text: &'a str,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

#[derive(Clone, Debug)]
pub struct CommitPattern {
    regex: fancy_regex::Regex,
}

impl CommitPattern {
    /// An expression that runs into the library's backtrack limit matches nothing.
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

#[derive(Clone, Debug)]
pub struct Compiled {
    pub pattern: CommitPattern,
    /// In lower case.
    pub sha_prefix: Option<String>,
}

#[derive(Clone, Debug)]
pub enum CompiledQuery {
    Empty,
    Invalid(String),
    Ok(Compiled),
}

pub fn compile_commit_query(query: CommitQuery<'_>) -> CompiledQuery {
    let text = query.text;
    if text.is_empty() {
        return CompiledQuery::Empty;
    }
    let mut source = if query.regex {
        text.to_owned()
    } else {
        regex::escape(text)
    };
    if query.whole_word {
        source = format!(r"(?<!\w)(?:{source})(?!\w)");
    }
    let fold = !query.case_sensitive;
    let source = match translate::ecma(&source, fold) {
        Ok(source) => source,
        Err(message) => return CompiledQuery::Invalid(message),
    };
    // Letter case is already spelled out in `source`; only back references still need the fold.
    match fancy_regex::RegexBuilder::new(&source)
        .backref_fold(Some(translate::ecma_upper))
        .build()
    {
        Ok(regex) => {
            let hex = (MIN_SHA_PREFIX..=MAX_SHA_PREFIX).contains(&text.len())
                && text.bytes().all(|b| b.is_ascii_hexdigit());
            CompiledQuery::Ok(Compiled {
                pattern: CommitPattern { regex },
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

impl SearchField {
    /// Its name on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Subject => "subject",
            Self::Body => "body",
            Self::AuthorName => "authorName",
            Self::AuthorEmail => "authorEmail",
            Self::CommitterName => "committerName",
            Self::CommitterEmail => "committerEmail",
            Self::Sha => "sha",
            Self::RefName => "refName",
            Self::TagAnnotation => "tagAnnotation",
            Self::ChangeRequestNumber => "changeRequestNumber",
            Self::ChangeRequestTitle => "changeRequestTitle",
        }
    }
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

/// The fields of one commit that match, in the order a result lists them.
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

#[cfg(test)]
#[path = "commit_tests.rs"]
mod commit_tests;
