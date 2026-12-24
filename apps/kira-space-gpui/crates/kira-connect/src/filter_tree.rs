//! The filters dialog's model, derived from the listings the tree has cached: nothing is fetched.

use std::collections::{BTreeMap, HashSet};

use kira_studio::tree::Tree;
use kira_wire::model::{TreeNode, TreeVisibility};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    On,
    Off,
    /// Visible, but something under it is hidden.
    Partial,
}

impl Check {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Check::On => "on",
            Check::Off => "off",
            Check::Partial => "partial",
        }
    }
}

/// Why a row's box would have no visible effect.
pub(crate) enum Blocked {
    Kind,
    /// The hidden ancestor's name.
    Ancestor(String),
}

pub(crate) struct NodeRow {
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) depth: usize,
    pub(crate) has_children: bool,
    pub(crate) child_count: usize,
    pub(crate) state: Check,
    pub(crate) blocked: Option<Blocked>,
}

pub(crate) struct Source<'a> {
    pub(crate) tree: &'a Tree,
    pub(crate) connection_id: &'a str,
    /// `database` and `bucket` rows are leaves, as in the tree.
    pub(crate) key_browser: bool,
}

impl<'a> Source<'a> {
    fn leaf(&self, node: &TreeNode) -> bool {
        if node.kind == "table" {
            return !node.has_children;
        }
        (self.key_browser && matches!(node.kind.as_str(), "database" | "bucket"))
            || matches!(node.kind.as_str(), "view" | "matview" | "topic")
    }

    fn children(&self, node: &TreeNode) -> Option<&'a [TreeNode]> {
        if self.leaf(node) {
            return None;
        }
        self.tree.children(self.connection_id, &node.path)
    }

    /// Every cached node of the connection.
    fn all(&self) -> Vec<&'a TreeNode> {
        let mut out = Vec::new();
        let mut stack = vec![self.tree.children(self.connection_id, "")];
        while let Some(next) = stack.pop() {
            for node in next.into_iter().flatten() {
                out.push(node);
                stack.push(self.tree.children(self.connection_id, &node.path));
            }
        }
        out
    }

    /// Cached nodes per kind, hidden or not.
    pub(crate) fn kinds(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for node in self.all() {
            *out.entry(node.kind.clone()).or_insert(0) += 1;
        }
        out
    }

    /// Nodes the tree will show, of nodes cached.
    pub(crate) fn preview(&self, hidden: &TreeVisibility) -> (usize, usize) {
        let all = self.all();
        let shown = all.iter().filter(|n| !own_hidden(hidden, n)).count();
        (shown, all.len())
    }

    fn matches(&self, node: &TreeNode, query: &str) -> bool {
        node.name.to_lowercase().contains(query)
            || self
                .children(node)
                .is_some_and(|c| c.iter().any(|c| self.matches(c, query)))
    }

    /// Looks at the whole cached subtree, whatever the dialog has expanded.
    fn state(&self, node: &TreeNode, hidden: &TreeVisibility) -> Check {
        if own_hidden(hidden, node) {
            return Check::Off;
        }
        match self.children(node) {
            Some(children) if children.iter().any(|c| self.state(c, hidden) != Check::On) => {
                Check::Partial
            }
            _ => Check::On,
        }
    }

    /// The object rows. A name filter keeps matching branches, opened.
    pub(crate) fn rows(
        &self,
        hidden: &TreeVisibility,
        expanded: &HashSet<String>,
        query: &str,
    ) -> Vec<NodeRow> {
        let query = query.trim().to_lowercase();
        let mut out = Vec::new();
        let root = self.tree.children(self.connection_id, "").unwrap_or(&[]);
        self.emit(root, 0, None, (hidden, expanded, &query), &mut out);
        out
    }

    fn emit(
        &self,
        nodes: &[TreeNode],
        depth: usize,
        hidden_ancestor: Option<&str>,
        view: (&TreeVisibility, &HashSet<String>, &str),
        out: &mut Vec<NodeRow>,
    ) {
        let (hidden, expanded, query) = view;
        for node in nodes {
            if !query.is_empty() && !self.matches(node, query) {
                continue;
            }
            let children = self.children(node);
            let blocked = if hidden.hidden_kinds.contains(&node.kind) {
                Some(Blocked::Kind)
            } else {
                hidden_ancestor.map(|name| Blocked::Ancestor(name.to_owned()))
            };
            out.push(NodeRow {
                path: node.path.clone(),
                name: node.name.clone(),
                kind: node.kind.clone(),
                depth,
                has_children: !self.leaf(node) && node.has_children,
                child_count: children.map_or(0, <[TreeNode]>::len),
                state: if hidden_ancestor.is_some() {
                    Check::Off
                } else {
                    self.state(node, hidden)
                },
                blocked,
            });
            let open = !query.is_empty() || expanded.contains(&node.path);
            if let Some(children) = children.filter(|_| open) {
                let below = if own_hidden(hidden, node) {
                    Some(node.name.as_str())
                } else {
                    hidden_ancestor
                };
                self.emit(children, depth + 1, below, view, out);
            }
        }
    }
}

fn own_hidden(hidden: &TreeVisibility, node: &TreeNode) -> bool {
    hidden.hidden_kinds.contains(&node.kind) || hidden.hidden_paths.contains(&node.path)
}

pub(crate) fn toggle_kind(hidden: &mut TreeVisibility, kind: &str) {
    match hidden.hidden_kinds.iter().position(|k| k == kind) {
        Some(at) => {
            hidden.hidden_kinds.remove(at);
        }
        None => hidden.hidden_kinds.push(kind.to_owned()),
    }
}

/// Hiding a container drops the entries beneath it; showing it restores its whole subtree.
pub(crate) fn toggle_node(hidden: &mut TreeVisibility, path: &str, state: Check) {
    let prefix = format!("{path}/");
    hidden
        .hidden_paths
        .retain(|p| p != path && !p.starts_with(&prefix));
    if state == Check::On {
        hidden.hidden_paths.push(path.to_owned());
    }
}
