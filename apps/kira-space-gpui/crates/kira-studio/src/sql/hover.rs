//! What a name under the pointer is, by the DDL. An unresolvable name has no card.

use std::ops::Range;

use super::nodes::{is_name, parse, unquoted_name};
use super::refs::{StatementRefs, statements_with_refs};
use super::{DdlColumn, DdlSchema, DdlTable, Node, NodeKind, SqlDialect};

const MAX_COLUMNS: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SqlHover {
    Table {
        range: Range<usize>,
        name: String,
        is_view: bool,
        /// `name  type`, at most the first 40.
        columns: Vec<String>,
        more: usize,
    },
    Column {
        range: Range<usize>,
        /// Title, then flags and description when there are any.
        lines: Vec<String>,
    },
}

fn table_hover(table: &DdlTable, node: &Node) -> SqlHover {
    SqlHover::Table {
        range: node.from..node.to,
        name: table.qualified_name(),
        is_view: table.is_view,
        columns: table
            .columns
            .iter()
            .take(MAX_COLUMNS)
            .map(|c| format!("{}  {}", c.name, c.data_type))
            .collect(),
        more: table.columns.len().saturating_sub(MAX_COLUMNS),
    }
}

fn column_hover(table: &DdlTable, column: &DdlColumn, node: &Node) -> SqlHover {
    let flags: Vec<&str> = [
        (column.primary_key, "PRIMARY KEY"),
        (column.not_null, "NOT NULL"),
        (column.unique, "UNIQUE"),
        (column.indexed, "INDEXED"),
    ]
    .into_iter()
    .filter_map(|(set, flag)| set.then_some(flag))
    .collect();
    let mut lines = vec![format!(
        "{}.{} — {}",
        table.name, column.name, column.data_type
    )];
    if !flags.is_empty() {
        lines.push(flags.join(", "));
    }
    lines.extend(column.description.clone().filter(|d| !d.is_empty()));
    SqlHover::Column {
        range: node.from..node.to,
        lines,
    }
}

/// The deepest node at `offset` and its parent.
fn leaf_at(root: &Node, offset: usize) -> (&Node, Option<&Node>) {
    let (mut node, mut parent) = (root, None);
    while let Some(child) = node
        .children
        .iter()
        .find(|c| c.from <= offset && offset <= c.to)
    {
        parent = Some(node);
        node = child;
    }
    (node, parent)
}

/// `qualifier.column`: through the statement's aliases, else a table of that name.
fn qualified_column(
    schema: &DdlSchema,
    statement: Option<&StatementRefs<'_>>,
    qualifier: &str,
    column: &str,
    node: &Node,
) -> Option<SqlHover> {
    let table = statement
        .and_then(|s| s.resolve(qualifier))
        .and_then(|r| schema.find(r.schema.as_deref(), &r.name))
        .or_else(|| {
            let shadowed = statement.is_some_and(|s| s.is_cte(qualifier));
            (!shadowed).then(|| schema.find(None, qualifier)).flatten()
        })?;
    Some(column_hover(table, table.column(column)?, node))
}

pub fn sql_hover(
    dialect: SqlDialect,
    schema: &DdlSchema,
    source: &str,
    offset: usize,
) -> Option<SqlHover> {
    if schema.tables.is_empty() {
        return None;
    }
    let root = parse(dialect, source);
    let (node, parent) = leaf_at(&root, offset);
    if !is_name(node) {
        return None;
    }
    let statements = statements_with_refs(&root, source);
    let statement = statements.iter().find(|s| s.contains(offset));
    let word = unquoted_name(node, source);

    if let Some(composite) = parent.filter(|p| p.kind == NodeKind::CompositeIdentifier) {
        let parts: Vec<&Node> = composite.children.iter().filter(|n| is_name(n)).collect();
        let index = parts.iter().position(|p| p.from == node.from)?;
        // The leading part of a dotted name reads as a table or alias of its own.
        if let Some(qualifier) = index.checked_sub(1).map(|i| parts[i]) {
            let qualifier = unquoted_name(qualifier, source);
            return qualified_column(schema, statement, &qualifier, &word, node);
        }
    }

    if let Some(table) = schema.find(None, &word) {
        return Some(table_hover(table, node));
    }
    // A bare column: only when exactly one referenced table declares it.
    let mut declaring = statement?
        .refs
        .iter()
        .filter_map(|r| schema.find(r.schema.as_deref(), &r.name))
        .filter_map(|t| Some((t, t.column(&word)?)));
    match (declaring.next(), declaring.next()) {
        (Some((table, column)), None) => Some(column_hover(table, column, node)),
        _ => None,
    }
}
