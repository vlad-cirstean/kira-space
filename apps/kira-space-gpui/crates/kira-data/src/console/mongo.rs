//! `db.<collection>.<method>(…)`: lint, format and completion.

use kira_editor::{Completion, CompletionKind, Completions};
use kira_i18n::messages::catalog::{shared, studio};
use kira_studio::sql::{LexOptions, Problem, Reason, Statement, split_statements};

use super::shell;

const METHODS: &[&str] = &[
    "find",
    "findOne",
    "insertOne",
    "insertMany",
    "updateOne",
    "updateMany",
    "deleteOne",
    "deleteMany",
    "countDocuments",
    "aggregate",
];

const OPERATORS: &[&str] = &[
    "$eq",
    "$ne",
    "$gt",
    "$gte",
    "$lt",
    "$lte",
    "$in",
    "$nin",
    "$exists",
    "$type",
    "$regex",
    "$options",
    "$and",
    "$or",
    "$nor",
    "$not",
    "$all",
    "$elemMatch",
    "$size",
];

/// The BSON constructors the adapter can build, as snippets.
const CONSTRUCTORS: &[(&str, &str)] = &[
    ("ObjectId", "ObjectId('$0')"),
    ("ISODate", "ISODate('$0')"),
    ("Date", "Date('$0')"),
    ("NumberLong", "NumberLong('$0')"),
    ("NumberInt", "NumberInt($0)"),
    ("NumberDecimal", "NumberDecimal('$0')"),
];

pub(super) fn lex_options() -> LexOptions {
    LexOptions {
        slash_comments: true,
        ..LexOptions::for_dialect(None)
    }
}

struct Call<'a> {
    collection: &'a str,
    method: &'a str,
    method_at: usize,
    open: usize,
}

fn name_end(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let first = *bytes.get(at)?;
    (first.is_ascii_alphabetic() || first == b'_').then(|| {
        at + bytes[at..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
            .count()
    })
}

fn call(text: &str) -> Option<Call<'_>> {
    let start = text.len() - text.trim_start().len();
    let collection_at = text[start..].strip_prefix("db.").map(|_| start + 3)?;
    let collection_end = name_end(text, collection_at)?;
    let method_at = text[collection_end..]
        .starts_with('.')
        .then_some(collection_end + 1)?;
    let method_end = name_end(text, method_at)?;
    let rest = text[method_end..].trim_start();
    rest.starts_with('(').then(|| Call {
        collection: &text[collection_at..collection_end],
        method: &text[method_at..method_end],
        method_at,
        open: text.len() - rest.len(),
    })
}

/// Visits the bytes of `text[from..to]` that are outside a string.
fn outside_strings(text: &str, from: usize, to: usize, mut visit: impl FnMut(usize, u8) -> bool) {
    let mut i = from;
    while i < to {
        let byte = text.as_bytes()[i];
        if byte == b'\'' || byte == b'"' {
            i = shell::string_end(text, i).unwrap_or(to);
            continue;
        }
        if !visit(i, byte) {
            return;
        }
        i += 1;
    }
}

/// The `)` matching the `(` at `open`, else the end.
fn closing_paren(text: &str, open: usize) -> usize {
    let mut depth = 0usize;
    let mut found = text.len();
    outside_strings(text, open, text.len(), |at, byte| {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    found = at;
                    return false;
                }
            }
            _ => {}
        }
        true
    });
    found
}

/// The trimmed, non-empty arguments of `text[from..to]` and where each starts.
fn arguments(text: &str, from: usize, to: usize) -> Vec<(usize, &str)> {
    let mut depth = 0i32;
    let mut cuts = Vec::new();
    outside_strings(text, from, to, |at, byte| {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => cuts.push(at),
            _ => {}
        }
        true
    });
    let mut start = from;
    let mut out = Vec::new();
    for end in cuts.into_iter().chain([to]) {
        let raw = text.get(start..end).unwrap_or_default();
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            out.push((start + raw.len() - raw.trim_start().len(), trimmed));
        }
        start = end + 1;
    }
    out
}

/// Past whitespace and comments.
fn skip_trivia(text: &str) -> usize {
    let mut rest = text.trim_start();
    loop {
        rest = if let Some(line) = rest.strip_prefix("//") {
            line.split_once('\n').map_or("", |(_, after)| after)
        } else if let Some(block) = rest.strip_prefix("/*") {
            block.split_once("*/").map_or("", |(_, after)| after)
        } else {
            return text.len() - rest.len();
        }
        .trim_start();
    }
}

fn bracket(range: std::ops::Range<usize>, unmatched: bool, open: u8) -> Problem {
    let message = if unmatched {
        studio::CONSOLE_LINT_UNMATCHED_ERROR
    } else {
        studio::CONSOLE_LINT_UNBALANCED_ERROR
    };
    Problem::error(range, message).with("char", char::from(open).to_string().as_str())
}

pub(super) fn bracket_problems(text: &str) -> Vec<Problem> {
    let bytes = text.as_bytes();
    let mut problems = Vec::new();
    let mut open: Vec<(u8, usize)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        match byte {
            b'/' if matches!(bytes.get(i + 1), Some(b'/' | b'*')) => {
                i += skip_comment(&text[i..]);
                continue;
            }
            b'\'' | b'"' => {
                let Some(end) = shell::string_end(text, i) else {
                    problems.push(Problem::error(
                        i..text.len(),
                        shared::SQL_LINT_UNTERMINATED_STRING_ERROR,
                    ));
                    return problems;
                };
                i = end;
                continue;
            }
            b'(' | b'[' | b'{' => open.push((byte, i)),
            b')' | b']' | b'}' => {
                let pair = match byte {
                    b')' => b'(',
                    b']' => b'[',
                    _ => b'{',
                };
                if open.last().is_some_and(|(held, _)| *held == pair) {
                    open.pop();
                } else {
                    problems.push(bracket(i..i + 1, true, byte));
                }
            }
            _ => {}
        }
        i += 1;
    }
    problems.extend(
        open.into_iter()
            .map(|(held, at)| bracket(at..at + 1, false, held)),
    );
    problems
}

/// The length of the comment `text` starts with.
fn skip_comment(text: &str) -> usize {
    if text.starts_with("//") {
        text.find('\n').unwrap_or(text.len())
    } else {
        text[2..].find("*/").map_or(text.len(), |at| at + 4)
    }
}

fn shape_reason() -> Reason {
    Reason {
        message: studio::CONSOLE_FORMAT_MONGO_SHAPE_ERROR,
        params: vec![("pattern", "db.<collection>.<method>(…)".into())],
    }
}

fn method_reason(call: &Call<'_>) -> Reason {
    let method = format!("db.{}.{}()", call.collection, call.method);
    Reason {
        message: studio::CONSOLE_FORMAT_MONGO_METHOD_ERROR,
        params: vec![("method", method.as_str().into())],
    }
}

fn statement_problems(text: &str) -> Vec<Problem> {
    let Some(call) = call(text) else {
        let reason = shape_reason();
        let mut problem = Problem::error(0..text.len(), reason.message);
        problem.params = reason.params;
        return vec![problem];
    };
    if !METHODS.contains(&call.method) {
        let reason = method_reason(&call);
        let mut problem = Problem::error(
            call.method_at..call.method_at + call.method.len(),
            reason.message,
        );
        problem.params = reason.params;
        return vec![problem];
    }
    let close = closing_paren(text, call.open);
    for (at, argument) in arguments(text, call.open + 1, close) {
        if let Err(failed) = shell::check(argument) {
            let offset = shell::shown_offset(argument, failed);
            return vec![
                Problem::error(
                    at..at + argument.len(),
                    studio::CONSOLE_LINT_INVALID_ARGUMENT_ERROR,
                )
                .with("offset", offset.to_string().as_str()),
            ];
        }
    }
    Vec::new()
}

pub(super) fn problems(text: &str) -> Vec<Problem> {
    split_statements(text, &lex_options())
        .into_iter()
        .flat_map(|Statement { start, end, .. }| {
            let raw = text.get(start..end).unwrap_or_default();
            let mut found = bracket_problems(raw);
            let mut shift = start;
            if found.is_empty() {
                let lead = skip_trivia(raw);
                if lead < raw.len() {
                    found = statement_problems(&raw[lead..]);
                    shift += lead;
                }
            }
            for problem in &mut found {
                problem.range = problem.range.start + shift..problem.range.end + shift;
            }
            found
        })
        .collect()
}

/// One statement reindented: two or more arguments go one per line.
pub(super) fn format_statement(statement: &str) -> Result<String, Reason> {
    let call = call(statement).ok_or_else(shape_reason)?;
    if !METHODS.contains(&call.method) {
        return Err(method_reason(&call));
    }
    let close = closing_paren(statement, call.open);
    // A chained `.limit(5)` would be dropped by the rebuild below.
    if statement
        .get(close + 1..)
        .is_some_and(|rest| !rest.trim().is_empty())
    {
        return Err(Reason {
            message: studio::CONSOLE_FORMAT_TRAILING_ERROR,
            params: Vec::new(),
        });
    }
    let args = arguments(statement, call.open + 1, close)
        .into_iter()
        .map(|(_, raw)| {
            shell::beautify(raw).map_err(|failed| Reason {
                message: studio::BEAUTIFY_INVALID_DOCUMENT_ERROR,
                params: vec![(
                    "offset",
                    shell::shown_offset(raw, failed).to_string().as_str().into(),
                )],
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let head = format!("db.{}.{}", call.collection, call.method);
    Ok(match args.as_slice() {
        [] => format!("{head}()"),
        [one] => format!("{head}({one})"),
        many => {
            let indented: Vec<String> = many
                .iter()
                .map(|a| format!("  {}", a.replace('\n', "\n  ")))
                .collect();
            format!("{head}(\n{}\n)", indented.join(",\n"))
        }
    })
}

/// The collection of the last `db.<collection>.<method>(` in `before`.
fn called_collection(before: &str) -> Option<&str> {
    before
        .match_indices("db.")
        .filter_map(|(at, _)| {
            let word = before[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            call(&before[at..]).filter(|_| !word).map(|c| c.collection)
        })
        .last()
}

fn option(label: &str, kind: CompletionKind) -> Completion {
    Completion {
        label: label.to_owned(),
        insert: None,
        detail: None,
        kind: Some(kind),
        boost: 0,
        snippet: false,
    }
}

/// Collections after `db.`, methods after `db.x.`, operators on `$`, else sampled fields of the
/// called collection and the constructors.
pub(super) fn completion(
    text: &str,
    offset: usize,
    collections: &[String],
    fields: impl Fn(&str) -> Vec<String>,
) -> Option<Completions> {
    let head = text.get(..offset)?;
    let from = head
        .bytes()
        .rposition(|b| !(b.is_ascii_alphanumeric() || b == b'_' || b == b'$'))
        .map_or(0, |at| at + 1);
    let (before, word) = head.split_at(from);
    let after_db = |prefix: &str| {
        prefix.ends_with("db.")
            && !prefix[..prefix.len() - 3]
                .ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
    };
    let member_of_db = before.strip_suffix('.').is_some_and(|head| {
        let name = head
            .bytes()
            .rposition(|b| !(b.is_ascii_alphanumeric() || b == b'_' || b == b'$'))
            .map_or(0, |at| at + 1);
        name < head.len() && after_db(&head[..name])
    });
    let options: Vec<Completion> = if after_db(before) {
        collections
            .iter()
            .map(|c| option(c, CompletionKind::Variable))
            .collect()
    } else if member_of_db {
        METHODS
            .iter()
            .map(|m| option(m, CompletionKind::Method))
            .collect()
    } else if word.starts_with('$') {
        OPERATORS
            .iter()
            .map(|o| option(o, CompletionKind::Keyword))
            .collect()
    } else if word.starts_with(|c: char| c.is_ascii_alphabetic()) {
        let sampled = called_collection(before).map(fields).unwrap_or_default();
        sampled
            .iter()
            .map(|f| option(f, CompletionKind::Property))
            .chain(CONSTRUCTORS.iter().map(|(name, insert)| Completion {
                insert: Some((*insert).to_owned()),
                snippet: true,
                ..option(name, CompletionKind::Function)
            }))
            .collect()
    } else {
        return None;
    };
    (!options.is_empty()).then_some(Completions {
        from,
        options,
        incomplete: false,
    })
}
