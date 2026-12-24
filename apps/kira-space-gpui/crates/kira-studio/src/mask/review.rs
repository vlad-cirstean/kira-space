//! New columns: the live columns that no rule masks and nobody allowed, which the MCP agent does
//! not get. The reviewed list is the connection file's `mask_review.columns`, in the order written.

use kira_core::behaviour::query::Needle;
use std::collections::{HashMap, HashSet};

use kira_wire::maskreview::ListedColumn;

/// Kinds with fixed columns to review.
pub fn applies(kind: &str) -> bool {
    matches!(
        kind,
        "postgres" | "mysql" | "mariadb" | "clickhouse" | "sqlite"
    )
}

/// A rule of the connection file, as far as review reads it.
#[derive(Clone, Copy, Debug)]
pub struct ColumnRule<'a> {
    pub column: &'a str,
    pub kind: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Masked,
    Reviewed,
    Pending,
}

#[derive(Clone, Copy, Debug)]
pub struct Row<'a> {
    pub column: &'a ListedColumn,
    pub state: State,
    /// The kind of the covering rule.
    pub rule_kind: Option<&'a str>,
}

/// A rule covers a column by name, ignoring case: result columns carry no reliable table.
pub fn rows<'a>(
    live: &'a [ListedColumn],
    rules: &[ColumnRule<'a>],
    reviewed: &[String],
) -> Vec<Row<'a>> {
    let reviewed: HashSet<&str> = reviewed.iter().map(String::as_str).collect();
    // The first rule of a name wins.
    let mut kinds: HashMap<String, &str> = HashMap::new();
    for rule in rules {
        kinds.entry(rule.column.to_lowercase()).or_insert(rule.kind);
    }
    live.iter()
        .map(|column| {
            let rule = kinds.get(&column.column.to_lowercase()).copied();
            let state = match rule {
                Some(_) => State::Masked,
                None if reviewed.contains(column.r#ref.as_str()) => State::Reviewed,
                None => State::Pending,
            };
            Row {
                column,
                state,
                rule_kind: rule,
            }
        })
        .collect()
}

pub fn waiting(rows: &[Row<'_>]) -> usize {
    rows.iter().filter(|r| r.state == State::Pending).count()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Pending,
}

/// The user's choice, else the waiting columns while there are any.
pub fn effective_filter(choice: Option<Filter>, waiting: usize) -> Filter {
    choice.unwrap_or(if waiting > 0 {
        Filter::Pending
    } else {
        Filter::All
    })
}

pub fn shown<'a>(rows: &[Row<'a>], filter: Filter, search: &str) -> Vec<Row<'a>> {
    let needle = Needle::new(search);
    rows.iter()
        .filter(|r| filter == Filter::All || r.state == State::Pending)
        .filter(|r| needle.matches(&r.column.r#ref))
        .copied()
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    Done,
    Waiting(usize),
}

/// `on` when the file holds `mask_review`; `loaded` when the listing answered as applicable.
pub fn status(on: bool, loaded: bool, waiting: usize) -> Status {
    match (on, loaded && waiting > 0) {
        (false, _) => Status::Off,
        (true, false) => Status::Done,
        (true, true) => Status::Waiting(waiting),
    }
}

/// The reviewed list with `column_ref` allowed or taken back.
pub fn allow(reviewed: &[String], column_ref: &str, allowed: bool) -> Vec<String> {
    let mut next = unique(reviewed.iter().map(String::as_str));
    if !allowed {
        next.retain(|held| held != column_ref);
    } else if !next.iter().any(|held| held == column_ref) {
        next.push(column_ref.to_owned());
    }
    next
}

/// The reviewed list with every live column allowed. Turning review on starts from an empty one.
pub fn allow_all(reviewed: &[String], live: &[ListedColumn]) -> Vec<String> {
    let refs = live.iter().map(|c| c.r#ref.as_str());
    unique(reviewed.iter().map(String::as_str).chain(refs))
}

fn unique<'a>(refs: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    refs.filter(|r| seen.insert(*r))
        .map(str::to_owned)
        .collect()
}
