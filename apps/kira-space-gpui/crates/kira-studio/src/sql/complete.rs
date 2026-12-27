//! SQL completion: `alias.` columns, `schema.` tables, else table names and the dialect's words.

use std::collections::HashSet;

use super::nodes::{parse, unquote_ident};
use super::refs::statements_with_refs;
use super::{
    DdlSchema, DdlTable, SqlDialect, ident_needs_quoting, keywords_for, quote_ident, types_for,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateKind {
    Table,
    Column,
    Keyword,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub label: String,
    /// The quoted form, when the name needs one.
    pub insert: Option<String>,
    /// A column's type.
    pub detail: Option<String>,
    pub kind: CandidateKind,
    pub boost: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidates {
    /// Where the replacement starts; it ends at the cursor.
    pub from: usize,
    pub options: Vec<Candidate>,
}

fn name(dialect: SqlDialect, label: &str, kind: CandidateKind) -> Candidate {
    Candidate {
        label: label.to_owned(),
        insert: ident_needs_quoting(label).then(|| quote_ident(Some(dialect), label)),
        detail: None,
        kind,
        boost: 0,
    }
}

fn columns(dialect: SqlDialect, table: &DdlTable) -> Vec<Candidate> {
    table
        .columns
        .iter()
        .map(|c| Candidate {
            detail: Some(c.data_type.clone()),
            boost: i32::from(c.primary_key),
            ..name(dialect, &c.name, CandidateKind::Column)
        })
        .collect()
}

/// Uppercased keywords and type names, each once.
fn keywords(dialect: SqlDialect) -> Vec<Candidate> {
    let mut words: Vec<String> = keywords_for(dialect)
        .iter()
        .chain(types_for(dialect).iter())
        .map(|w| w.to_uppercase())
        .collect();
    words.sort_unstable();
    words.dedup();
    words
        .into_iter()
        .map(|label| Candidate {
            label,
            insert: None,
            detail: None,
            kind: CandidateKind::Keyword,
            boost: 0,
        })
        .collect()
}

fn word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

/// Where the run of bytes `keep` accepts that ends at the end of `text` starts.
fn run_start(text: &str, keep: impl Fn(u8) -> bool) -> usize {
    text.bytes().rposition(|b| !keep(b)).map_or(0, |at| at + 1)
}

/// The name before a trailing `.`: bare, `"x"`, `` `x` `` or `[x]`.
fn qualifier(before: &str) -> Option<String> {
    let head = before.strip_suffix('.')?;
    let bytes = head.as_bytes();
    let start = match *bytes.last()? {
        quote @ (b'"' | b'`') => {
            let mut at = head.len() - 1;
            loop {
                let open = bytes[..at].iter().rposition(|&b| b == quote)?;
                // A doubled quote is part of the name.
                if open > 0 && bytes[open - 1] == quote {
                    at = open - 1;
                } else {
                    break open;
                }
            }
        }
        b']' => head.rfind('[')?,
        _ => {
            let start = run_start(head, word_byte);
            let first = *bytes.get(start)?;
            if !(first.is_ascii_alphabetic() || first == b'_') {
                return None;
            }
            start
        }
    };
    Some(unquote_ident(&head[start..]))
}

/// Whether a table name is expected: after `FROM`, `JOIN`, `UPDATE`, `INTO` or `TABLE`.
fn at_relation(before: &str) -> bool {
    let trimmed = before.trim_end();
    trimmed.len() < before.len()
        && ["from", "join", "update", "into", "table"]
            .iter()
            .any(|word| {
                trimmed[run_start(trimmed, |b| b.is_ascii_alphanumeric() || b == b'_')..]
                    .eq_ignore_ascii_case(word)
            })
}

fn qualified_columns(
    dialect: SqlDialect,
    schema: &DdlSchema,
    source: &str,
    offset: usize,
    qualifier: &str,
) -> Option<Vec<Candidate>> {
    let root = parse(dialect, source);
    let statements = statements_with_refs(&root, source);
    let table = statements
        .iter()
        .find(|s| s.contains(offset))
        .and_then(|s| s.resolve(qualifier))
        .and_then(|r| schema.find(r.schema.as_deref(), &r.name));
    if let Some(table) = table {
        return Some(columns(dialect, table));
    }
    let in_schema: Vec<Candidate> = schema
        .tables
        .iter()
        .filter(|t| {
            t.schema
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(qualifier))
        })
        .map(|t| name(dialect, &t.name, CandidateKind::Table))
        .collect();
    (!in_schema.is_empty()).then_some(in_schema)
}

/// Where the word under the caret starts.
fn word_start(source: &str, offset: usize) -> Option<usize> {
    let before = source.get(..offset)?;
    Some(run_start(before, |b| word_byte(b) || !b.is_ascii()))
}

/// The dialect's keywords and types alone, for text with no schema to read names from.
pub fn keyword_completion(
    dialect: SqlDialect,
    source: &str,
    offset: usize,
    explicit: bool,
) -> Option<Candidates> {
    let from = word_start(source, offset)?;
    (explicit || from < offset).then(|| Candidates {
        from,
        options: keywords(dialect),
    })
}

/// `relations` are the tree's table names, offered where a table is expected. `explicit`: the user
/// asked, so a bare cursor offers too.
pub fn sql_completion(
    dialect: SqlDialect,
    schema: &DdlSchema,
    relations: &[String],
    source: &str,
    offset: usize,
    explicit: bool,
) -> Option<Candidates> {
    let from = word_start(source, offset)?;
    let head = &source[..from];
    let typed = from < offset;
    let has_schema = !schema.tables.is_empty();

    if let Some(qualifier) = qualifier(head) {
        let options = qualified_columns(dialect, schema, source, offset, &qualifier)?;
        return Some(Candidates { from, options });
    }
    let wants_relation = at_relation(head);
    if !has_schema {
        if relations.is_empty() {
            return None;
        }
        let options = if wants_relation {
            relations
                .iter()
                .map(|r| name(dialect, r, CandidateKind::Table))
                .collect()
        } else if typed || explicit {
            keywords(dialect)
        } else {
            return None;
        };
        return Some(Candidates { from, options });
    }
    if !typed && !wants_relation && !explicit {
        return None;
    }
    // Schema names, then table names, then tree relations the DDL does not know.
    let mut known = HashSet::new();
    let mut options = Vec::new();
    let declared = schema
        .tables
        .iter()
        .flat_map(|t| t.schema.iter().chain([&t.name]));
    let extra = relations.iter().filter(|_| wants_relation);
    for label in declared.chain(extra) {
        if known.insert(label.to_lowercase()) {
            options.push(name(dialect, label, CandidateKind::Table));
        }
    }
    if typed || explicit {
        options.extend(keywords(dialect));
    }
    Some(Candidates { from, options })
}
