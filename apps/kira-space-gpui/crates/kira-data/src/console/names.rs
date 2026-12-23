//! What a console's completion reads off the tree's loaded rows.

use std::collections::HashSet;

use kira_studio::tree::TreeRow;

/// Loaded names around a console's path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeNames {
    /// The database or schema unqualified names resolve in; empty when unknown.
    pub container: String,
    pub relations: Vec<String>,
    pub collections: Vec<String>,
}

/// The leading database and schema segments of `path`.
fn container_of(path: &str) -> String {
    path.split('/')
        .take_while(|segment| segment.starts_with("database:") || segment.starts_with("schema:"))
        .collect::<Vec<_>>()
        .join("/")
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn relation(row: &TreeRow) -> bool {
    matches!(row.kind.as_str(), "table" | "view" | "matview")
}

/// The one that is connected, else the one named `wanted`, else the only one.
fn pick<'a>(rows: &[&'a TreeRow], wanted: Option<&str>) -> Option<&'a TreeRow> {
    rows.iter()
        .find(|r| r.detail.as_deref() == Some("connected"))
        .or_else(|| rows.iter().find(|r| Some(r.name.as_str()) == wanted))
        .or_else(|| (rows.len() == 1).then(|| &rows[0]))
        .copied()
}

/// A console at the connection's root resolves in the database, on Postgres the schema, the tree
/// has loaded and can name unambiguously.
fn root_container(rows: &[&TreeRow], kind: &str, database: Option<&str>) -> Option<String> {
    let of = |parent_path: &str, node: &str| -> Vec<&TreeRow> {
        rows.iter()
            .copied()
            .filter(|r| r.kind == node && parent(&r.path) == parent_path)
            .collect()
    };
    let db = pick(&of("", "database"), database)?;
    if kind != "postgres" {
        return Some(db.path.clone());
    }
    let schema = pick(&of(&db.path, "schema"), Some("public"))?;
    Some(schema.path.clone())
}

/// `rows` of every connection; `database` is the one the connection names.
pub fn tree_names(
    rows: &[TreeRow],
    connection_id: &str,
    path: &str,
    kind: &str,
    database: Option<&str>,
) -> TreeNames {
    let rows: Vec<&TreeRow> = rows
        .iter()
        .filter(|r| r.connection_id == connection_id)
        .collect();
    let mut container = container_of(path);
    let root = path.is_empty();
    let mut seen = HashSet::new();
    let relations = rows
        .iter()
        .filter(|r| relation(r) && (root || parent(&r.path) == container))
        .filter(|r| seen.insert(r.name.as_str()))
        .map(|r| r.name.clone())
        .collect();
    let database_segment = path
        .split('/')
        .next()
        .filter(|s| s.starts_with("database:"));
    let collections = rows
        .iter()
        .filter(|r| r.kind == "collection" && Some(parent(&r.path)) == database_segment)
        .map(|r| r.name.clone())
        .collect();
    if root {
        container = root_container(&rows, kind, database).unwrap_or_default();
    }
    TreeNames {
        container,
        relations,
        collections,
    }
}
