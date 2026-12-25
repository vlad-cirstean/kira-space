//! The flat row list of the project tree: saved connections and what was fetched under them.
//! Filters and search apply here, over cached nodes, and never change what is fetched.

use std::collections::{HashMap, HashSet};

use kira_core::behaviour::query::matches_query;
use kira_wire::model::{ConnectionState, ConnectionSummary, TreeNode, TreeVisibility};

/// Kinds that get their own folder, in render order.
const GROUPED_KINDS: [&str; 5] = ["view", "matview", "sequence", "function", "consumerGroup"];

/// A row that opens rather than expands. A key browser stops at its database or bucket.
pub fn is_leaf(node: &TreeNode, key_browser: bool) -> bool {
    if node.kind == "table" {
        return !node.has_children;
    }
    (key_browser && matches!(node.kind.as_str(), "database" | "bucket"))
        || matches!(node.kind.as_str(), "view" | "matview" | "topic")
}

/// `{connection}|{path}`; `''` is the connection's own row.
pub fn row_key(connection_id: &str, path: &str) -> String {
    format!("{connection_id}|{path}")
}

/// The path of a group folder. A real path never holds `#`.
fn group_path(parent: &str, kind: &str) -> String {
    format!("{parent}#{kind}")
}

/// The node a group folder collects under.
pub fn group_parent(path: &str) -> &str {
    path.rsplit_once('#').map_or(path, |(parent, _)| parent)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeRow {
    pub key: String,
    pub depth: usize,
    pub connection_id: String,
    pub path: String,
    /// A node kind, `connection` or `group`.
    pub kind: String,
    /// The kind a group folder collects.
    pub group_kind: Option<String>,
    pub name: String,
    pub has_children: bool,
    pub expanded: bool,
    pub loading: bool,
    pub detail: Option<String>,
    pub badges: Vec<String>,
    pub error: Option<String>,
    /// The name itself matches the search.
    pub matched: bool,
}

pub struct Rows {
    pub rows: Vec<TreeRow>,
    /// A search passed a node whose children were never fetched.
    pub incomplete: bool,
}

/// What the tree has cached, by row key.
#[derive(Default)]
pub struct Cache {
    pub children: HashMap<String, Vec<TreeNode>>,
    pub expanded: HashSet<String>,
    pub loading: HashSet<String>,
    pub errors: HashMap<String, String>,
    pub visibility: HashMap<String, TreeVisibility>,
}

struct View<'a> {
    cache: &'a Cache,
    connection_id: &'a str,
    hidden: Option<&'a TreeVisibility>,
    /// `database` and `bucket` rows are leaves: their keys open in a browse tab.
    key_browser: bool,
    query: &'a str,
}

impl View<'_> {
    fn visible(&self, node: &TreeNode) -> bool {
        self.hidden.is_none_or(|v| {
            !v.hidden_kinds.contains(&node.kind) && !v.hidden_paths.contains(&node.path)
        })
    }

    fn matches(&self, name: &str) -> bool {
        !self.query.is_empty() && matches_query(name, self.query)
    }

    /// Appends the children of `parent`; true when one of them or below matched.
    fn children(&self, parent: &str, nodes: &[TreeNode], depth: usize, out: &mut Rows) -> bool {
        let visible: Vec<&TreeNode> = nodes.iter().filter(|n| self.visible(n)).collect();
        let mut any = false;
        for node in &visible {
            if !GROUPED_KINDS.contains(&node.kind.as_str()) {
                any |= self.node(node, depth, out);
            }
        }
        for kind in GROUPED_KINDS {
            let members: Vec<&TreeNode> =
                visible.iter().copied().filter(|n| n.kind == kind).collect();
            if !members.is_empty() {
                any |= self.group(parent, kind, &members, depth, out);
            }
        }
        any
    }

    fn group(
        &self,
        parent: &str,
        kind: &str,
        members: &[&TreeNode],
        depth: usize,
        out: &mut Rows,
    ) -> bool {
        let path = group_path(parent, kind);
        let key = row_key(self.connection_id, &path);
        let natural = self.cache.expanded.contains(&key);
        let start = out.rows.len();
        out.rows.push(TreeRow {
            key,
            depth,
            connection_id: self.connection_id.to_owned(),
            path,
            kind: "group".into(),
            group_kind: Some(kind.to_owned()),
            has_children: true,
            ..TreeRow::default()
        });
        let mut any = false;
        for node in members {
            any |= self.node(node, depth + 1, out);
        }
        if !self.query.is_empty() && !any {
            out.rows.truncate(start);
            return false;
        }
        let expanded = natural || (!self.query.is_empty() && any);
        out.rows[start].expanded = expanded;
        if !expanded {
            out.rows.truncate(start + 1);
        }
        any
    }

    fn node(&self, node: &TreeNode, depth: usize, out: &mut Rows) -> bool {
        let key = row_key(self.connection_id, &node.path);
        let matched = self.matches(&node.name);
        let leaf = is_leaf(node, self.key_browser);
        let children = (!leaf).then(|| self.cache.children.get(&key)).flatten();
        let natural = !leaf && self.cache.expanded.contains(&key);
        let searching = !self.query.is_empty();
        if searching && node.has_children && !leaf && children.is_none() {
            out.incomplete = true;
        }
        let start = out.rows.len();
        out.rows.push(TreeRow {
            depth,
            connection_id: self.connection_id.to_owned(),
            path: node.path.clone(),
            kind: node.kind.clone(),
            name: node.name.clone(),
            has_children: !leaf && node.has_children,
            detail: node.detail.clone(),
            badges: node.badges.clone(),
            loading: self.cache.loading.contains(&key),
            error: self.cache.errors.get(&key).cloned(),
            matched,
            key,
            ..TreeRow::default()
        });
        // A search looks inside whatever is cached; it never fetches.
        let mut below = false;
        if let Some(children) = children
            && (searching || natural)
        {
            below = self.children(&node.path, children, depth + 1, out);
        }
        if searching && !matched && !below {
            out.rows.truncate(start);
            return false;
        }
        let expanded = natural || (searching && below);
        out.rows[start].expanded = expanded;
        if !expanded {
            out.rows.truncate(start + 1);
        }
        matched || below
    }
}

/// `query` is already trimmed and lower-cased.
pub(super) fn build(
    records: &[ConnectionSummary],
    state: impl Fn(&str) -> Option<ConnectionState>,
    cache: &Cache,
    query: &str,
) -> Rows {
    let mut out = Rows {
        rows: Vec::new(),
        incomplete: false,
    };
    for record in records {
        let key = row_key(&record.id, "");
        let view = View {
            cache,
            connection_id: &record.id,
            hidden: cache.visibility.get(&record.id),
            key_browser: state(&record.id).is_some_and(|s| s.caps["keyBrowser"] == true),
            query,
        };
        let children = cache.children.get(&key);
        let natural = cache.expanded.contains(&key);
        let searching = !query.is_empty();
        if searching && children.is_none() {
            out.incomplete = true;
        }
        let matched = view.matches(&record.name);
        let start = out.rows.len();
        out.rows.push(TreeRow {
            connection_id: record.id.clone(),
            kind: "connection".into(),
            name: record.name.clone(),
            has_children: true,
            loading: cache.loading.contains(&key),
            error: cache.errors.get(&key).cloned(),
            matched,
            key,
            ..TreeRow::default()
        });
        let mut below = false;
        if let Some(children) = children
            && (searching || natural)
        {
            below = view.children("", children, 1, &mut out);
        }
        if searching && !matched && !below {
            out.rows.truncate(start);
            continue;
        }
        let expanded = natural || (searching && below);
        out.rows[start].expanded = expanded;
        if !expanded {
            out.rows.truncate(start + 1);
        }
    }
    out.incomplete &= !query.is_empty();
    out
}
