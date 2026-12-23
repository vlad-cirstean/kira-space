//! What the DDL proves wrong: an unknown table, or an unknown column of a known one. Bare column
//! names would need a real binder.

use kira_i18n::messages::catalog::studio;

use super::nodes::{parse, unquoted_name};
use super::refs::{StatementRefs, TableRef, statements_with_refs};
use super::{DdlSchema, DdlTable, Node, NodeKind, Problem, SqlDialect};

fn unknown_tables(statement: &StatementRefs<'_>, schema: &DdlSchema, out: &mut Vec<Problem>) {
    for table in &statement.refs {
        if statement.is_cte(&table.name)
            || schema.find(table.schema.as_deref(), &table.name).is_some()
        {
            continue;
        }
        let name = match &table.schema {
            Some(qualifier) => format!("{qualifier}.{}", table.name),
            None => table.name.clone(),
        };
        out.push(
            Problem::error(
                table.from..table.from + name.len(),
                studio::CONSOLE_DIAGNOSTICS_UNKNOWN_TABLE_ERROR,
            )
            .warning()
            .with("table", name.as_str()),
        );
    }
}

/// The table `qualifier` stands for: an alias or table of the statement, else any DDL table. A
/// common table expression stands for itself.
fn table_of<'a>(
    statement: &StatementRefs<'_>,
    schema: &'a DdlSchema,
    qualifier: &str,
) -> Option<&'a DdlTable> {
    let aliased = |r: &&TableRef| {
        r.alias
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case(qualifier))
            || r.name.eq_ignore_ascii_case(qualifier)
    };
    match statement.refs.iter().rfind(aliased) {
        Some(r) if statement.is_cte(&r.name) => None,
        Some(r) => schema.find(r.schema.as_deref(), &r.name),
        None if statement.is_cte(qualifier) => None,
        None => schema.find(None, qualifier),
    }
}

fn composites<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    for child in &node.children {
        if child.kind == NodeKind::CompositeIdentifier {
            out.push(child);
        }
        composites(child, out);
    }
}

fn unknown_columns(
    source: &str,
    statement: &StatementRefs<'_>,
    schema: &DdlSchema,
    out: &mut Vec<Problem>,
) {
    let mut names = Vec::new();
    composites(statement.statement, &mut names);
    for node in names {
        if statement.refs.iter().any(|r| r.from == node.from) {
            continue;
        }
        let parts: Vec<&Node> = node
            .children
            .iter()
            .filter(|n| n.kind != NodeKind::Dot)
            .collect();
        let [.., qualifier, column] = parts.as_slice() else {
            continue;
        };
        let Some(table) = table_of(statement, schema, &unquoted_name(qualifier, source)) else {
            continue;
        };
        let name = unquoted_name(column, source);
        if table.column(&name).is_some() {
            continue;
        }
        out.push(
            Problem::error(
                column.from..column.to,
                studio::CONSOLE_DIAGNOSTICS_UNKNOWN_COLUMN_ERROR,
            )
            .warning()
            .with("table", table.name.as_str())
            .with("column", name.as_str()),
        );
    }
}

/// Empty when the schema declares no table.
pub fn ddl_problems(dialect: SqlDialect, source: &str, schema: &DdlSchema) -> Vec<Problem> {
    let mut out = Vec::new();
    if schema.tables.is_empty() {
        return out;
    }
    let root = parse(dialect, source);
    for statement in statements_with_refs(&root, source) {
        unknown_tables(&statement, schema, &mut out);
        unknown_columns(source, &statement, schema, &mut out);
    }
    out
}
