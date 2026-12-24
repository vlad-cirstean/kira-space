//! SQL rules: dialects, lexing, statement split, lint, keywords and the token tree. Offsets are
//! UTF-8 byte offsets. Every delimiter is ASCII, so the scanners walk bytes.

mod complete;
mod ddl;
mod diagnostics;
mod dialect;
mod explain;
mod format;
mod hover;
mod keywords;
mod lex;
mod lint;
mod nodes;
mod problem;
mod refs;
#[cfg(test)]
mod service_tests;
mod split;
#[cfg(test)]
mod tests;
mod tokens;
mod transaction;

/// Asks a window to open a connection's "Schema (DDL)" dialog: the tree's menu runs it, the data
/// slice serves it.
pub struct OpenSchema {
    pub connection_id: String,
}

impl kira_core::actions::Action for OpenSchema {
    const NAME: &'static str = "openSchema";
}

pub use complete::{Candidate, CandidateKind, Candidates, keyword_completion, sql_completion};
pub use ddl::{DdlColumn, DdlSchema, DdlTable, parse_ddl};
pub use diagnostics::ddl_problems;
pub use dialect::{SqlDialect, ident_needs_quoting, quote_ident, quote_literal};
pub use explain::is_explainable;
pub use format::{Formatted, Reason, format_script, format_sql, join_statements};
pub use hover::{SqlHover, sql_hover};
pub use keywords::{keywords_for, types_for};
pub use lex::{LexOptions, Span, SpanKind, scan_span};
pub use lint::{LintIssue, LintKind, lint_sql};
pub use problem::{Problem, lexical_problems};
pub use split::is_space;
pub use split::{
    Directive, Script, Statement, split_script, split_statements, statement_at_cursor,
    statement_at_offset, trimmed_start,
};
pub use tokens::{Node, NodeKind, TokenOptions, tokenize};
pub use transaction::{
    Failure, RunOutcome, SessionEnd, Target, Transactions, strip_leading_comments,
};
