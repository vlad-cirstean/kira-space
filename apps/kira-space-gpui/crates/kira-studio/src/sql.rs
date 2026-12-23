//! SQL rules: dialects, lexing, statement split, lint, keywords and the token tree. Offsets are
//! UTF-8 byte offsets. Every delimiter is ASCII, so the scanners walk bytes.

mod dialect;
mod explain;
mod keywords;
mod lex;
mod lint;
mod split;
#[cfg(test)]
mod tests;
mod tokens;
mod transaction;

pub use dialect::{SqlDialect, ident_needs_quoting, quote_ident, quote_literal};
pub use explain::is_explainable;
pub use keywords::{keywords_for, types_for};
pub use lex::{LexOptions, Span, SpanKind, scan_span};
pub use lint::{LintIssue, LintKind, lint_sql};
pub use split::{
    Directive, Script, Statement, split_script, split_statements, statement_at_cursor,
    statement_at_offset, trimmed_start,
};
pub use tokens::{Node, NodeKind, TokenOptions, tokenize};
pub use transaction::{
    Failure, RunOutcome, SessionEnd, Target, Transactions, strip_leading_comments,
};
