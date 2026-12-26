//! Format a script statement by statement: a statement that cannot be formatted stays as typed, and
//! each keeps its terminator.

use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::studio;
use sqlformat::{Dialect, FormatOptions, QueryParams};

use super::lex::{Span, SpanKind, scan_span};
use super::{
    Directive, LexOptions, Node, NodeKind, SqlDialect, Statement, TokenOptions, lexical_problems,
    split_script, tokenize,
};

/// Why one statement was left alone.
#[derive(Clone, Debug)]
pub struct Reason {
    pub message: Message,
    pub params: Vec<(&'static str, Arg)>,
}

#[derive(Debug)]
pub struct Formatted {
    pub text: String,
    /// Statement index and reason, in order.
    pub failures: Vec<(usize, Reason)>,
    /// False only when no statement formatted; `text` is then the input.
    pub ok: bool,
}

fn ends_in_line_comment(statement: &str, hash_comments: bool) -> bool {
    let last = statement.rsplit('\n').next().unwrap_or(statement);
    last.contains("--") || (hash_comments && last.contains('#'))
}

/// Joins with `;`, on its own line where a line comment would swallow it.
pub fn join_statements(statements: &[String], hash_comments: bool) -> String {
    let mut out = String::new();
    for (i, statement) in statements.iter().enumerate() {
        if i > 0 {
            out.push_str(";\n\n");
        }
        out.push_str(statement);
        if i + 1 < statements.len() && ends_in_line_comment(statement, hash_comments) {
            out.push('\n');
        }
    }
    out
}

/// A `DELIMITER` script: directives stay and each statement keeps its own terminator.
fn rebuild(
    source: &str,
    statements: &[Statement],
    formatted: &[String],
    directives: &[Directive],
    hash_comments: bool,
) -> String {
    let mut items: Vec<(usize, Option<usize>, &str)> = statements
        .iter()
        .enumerate()
        .map(|(i, s)| (s.start, Some(i), ""))
        .chain(
            directives
                .iter()
                .map(|d| (d.start, None, source[d.start..d.end].trim())),
        )
        .collect();
    items.sort_by_key(|item| item.0);
    let mut out = String::new();
    let mut after_directive = false;
    for (_, statement, directive) in items {
        if !out.is_empty() {
            out.push_str(if after_directive { "\n" } else { "\n\n" });
        }
        after_directive = statement.is_none();
        let Some(index) = statement else {
            out.push_str(directive);
            continue;
        };
        let body = &formatted[index];
        let held = &statements[index];
        let delimiter = held.delimiter.as_deref().unwrap_or(";");
        out.push_str(body);
        if source
            .get(held.end..)
            .is_some_and(|rest| rest.starts_with(delimiter))
        {
            if ends_in_line_comment(body, hash_comments) {
                out.push('\n');
            }
            out.push_str(delimiter);
        }
    }
    out
}

/// Formats each statement of `source` with `one`.
pub fn format_script(
    source: &str,
    options: &LexOptions,
    one: impl Fn(&str) -> Result<String, Reason>,
) -> Formatted {
    let script = split_script(source, options);
    let mut failures = Vec::new();
    let formatted: Vec<String> = script
        .statements
        .iter()
        .enumerate()
        .map(|(i, statement)| {
            one(&statement.text).unwrap_or_else(|reason| {
                failures.push((i, reason));
                statement.text.clone()
            })
        })
        .collect();
    let all_failed = !script.statements.is_empty() && failures.len() == script.statements.len();
    let text = if source.trim().is_empty() || script.statements.is_empty() || all_failed {
        source.to_owned()
    } else if script.directives.is_empty() {
        let mut joined = join_statements(&formatted, options.hash_comments);
        if source.trim_end().ends_with(';') {
            joined.push(';');
        }
        joined
    } else {
        rebuild(
            source,
            &script.statements,
            &formatted,
            &script.directives,
            options.hash_comments,
        )
    };
    Formatted {
        text,
        failures,
        ok: !all_failed,
    }
}

fn stray_backslash(node: &Node, source: &str) -> bool {
    matches!(node.kind, NodeKind::Punctuation | NodeKind::Operator)
        && node.text(source).contains('\\')
        || node
            .children
            .iter()
            .any(|child| stray_backslash(child, source))
}

/// The comments and quoted runs of `source`, in order.
fn spans(source: &str, options: &LexOptions) -> Vec<Span> {
    let (mut found, mut at) = (Vec::new(), 0);
    while at < source.len() {
        match scan_span(source, at, options) {
            Some(span) => {
                at = span.end.max(at + 1);
                found.push(span);
            }
            None => at += 1,
        }
    }
    found
}

fn is_comment(kind: SpanKind) -> bool {
    matches!(kind, SpanKind::LineComment | SpanKind::BlockComment)
}

/// `source` with each quoted run's content replaced by as many `x`, so the formatter, whose
/// tokenizer reads escapes and dollar strings its own way, lays out the statement as it is without
/// seeing inside any of them.
fn mask(source: &str, spans: &[Span]) -> String {
    let (mut out, mut from) = (String::new(), 0);
    for span in spans.iter().filter(|span| !is_comment(span.kind)) {
        let text = &source[span.start..span.end];
        let inner = "x".repeat(text.chars().count().saturating_sub(2));
        let (open, close) = match span.kind {
            SpanKind::Quote(quote) => (char::from(quote), char::from(quote)),
            SpanKind::BracketIdent => ('"', '"'),
            _ => ('\'', '\''),
        };
        out.push_str(&source[from..span.start]);
        out.push(open);
        out.push_str(&inner);
        out.push(close);
        from = span.end;
    }
    out.push_str(&source[from..]);
    out
}

/// What must read the same before and after: quoted runs exactly, comments but for blanks.
fn held(source: &str, spans: &[Span]) -> Vec<(SpanKind, String)> {
    spans
        .iter()
        .map(|span| {
            let text = &source[span.start..span.end];
            let text = if is_comment(span.kind) {
                text.split_whitespace().collect()
            } else {
                text.to_owned()
            };
            (span.kind, text)
        })
        .collect()
}

/// Whether the comment at `span` is a one-line block comment that ends the line of some code.
fn closes_line(statement: &str, span: &Span) -> bool {
    let before = statement[..span.start]
        .rsplit('\n')
        .next()
        .unwrap_or_default();
    let after = statement[span.end..].split('\n').next().unwrap_or_default();
    span.kind == SpanKind::BlockComment
        && !statement[span.start..span.end].contains('\n')
        && !before.trim().is_empty()
        && matches!(after.trim(), "" | ";" | ",")
}

/// Lays `statement` out with `layout`, and `None` unless every quoted run and comment came through.
fn keeping_literals(
    statement: &str,
    lex: &LexOptions,
    layout: impl Fn(&str) -> String,
) -> Option<String> {
    let originals = spans(statement, lex);
    let masked = mask(statement, &originals);
    let laid = layout(&masked);
    let found = spans(&laid, lex);
    if held(&masked, &spans(&masked, lex)) != held(&laid, &found) {
        return None;
    }
    let (mut out, mut from) = (String::new(), 0);
    let mut line_comment_end = None;
    for (span, original) in found.iter().zip(&originals) {
        out.push_str(&laid[from..span.start]);
        from = span.end;
        if !is_comment(span.kind) {
            out.push_str(&statement[original.start..original.end]);
            continue;
        }
        let kept = out.trim_end().len();
        // `sqlformat` drops a block comment to its own line; one that closed a line stays there.
        if closes_line(statement, original) && kept > 0 && line_comment_end != Some(kept) {
            out.truncate(kept);
            out.push(' ');
        }
        out.push_str(&laid[span.start..span.end]);
        if span.kind == SpanKind::LineComment {
            line_comment_end = Some(out.trim_end().len());
        }
    }
    out.push_str(&laid[from..]);
    Some(out)
}

/// Keyword case stays as typed: uppercasing rewrites identifiers that collide with a keyword. A
/// statement with an unterminated run or an unbalanced parenthesis is refused.
pub fn format_sql(source: &str, dialect: SqlDialect) -> Formatted {
    let lex = dialect.lex_options();
    let options = FormatOptions {
        dialect: match dialect {
            SqlDialect::Postgres => Dialect::PostgreSql,
            _ => Dialect::Generic,
        },
        ..FormatOptions::default()
    };
    let tokens = TokenOptions::for_dialect(dialect);
    format_script(source, &lex, |statement| {
        // `sqlformat` never fails, so a client command such as `\dt` is refused here.
        if stray_backslash(&tokenize(statement, &tokens), statement) {
            return Err(Reason {
                message: studio::CONSOLE_FORMAT_ENGINE_ERROR,
                params: vec![("message", Arg::from("Unexpected \"\\\""))],
            });
        }
        match lexical_problems(statement, &lex).into_iter().next() {
            Some(problem) => Err(Reason {
                message: problem.message,
                params: problem.params,
            }),
            None => keeping_literals(statement, &lex, |masked| {
                sqlformat::format(masked, &QueryParams::None, &options)
            })
            .ok_or_else(|| Reason {
                message: studio::CONSOLE_FORMAT_ENGINE_ERROR,
                params: vec![("message", Arg::from("Literal would change"))],
            }),
        }
    })
}
