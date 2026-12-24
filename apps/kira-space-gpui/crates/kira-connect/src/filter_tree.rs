//! The filters dialog's model, derived from the listings the tree has cached: nothing is fetched.

use std::collections::{BTreeMap, HashMap, HashSet};

use kira_core::behaviour::query::Needle;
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
        let hidden = Hidden::of(hidden);
        let all = self.all();
        let shown = all.iter().filter(|n| !hidden.own(n)).count();
        (shown, all.len())
    }

    fn matches(&self, node: &'a TreeNode, walk: &mut Walk<'a>) -> bool {
        if let Some(&found) = walk.matched.get(node.path.as_str()) {
            return found;
        }
        let mut found = walk.needle.matches(&node.name);
        for child in self.children(node).unwrap_or(&[]) {
            found |= self.matches(child, walk);
        }
        walk.matched.insert(&node.path, found);
        found
    }

    /// Looks at the whole cached subtree, whatever the dialog has expanded.
    fn state(&self, node: &'a TreeNode, walk: &mut Walk<'a>) -> Check {
        if walk.hidden.own(node) {
            return Check::Off;
        }
        if let Some(&state) = walk.states.get(node.path.as_str()) {
            return state;
        }
        let mut state = Check::On;
        for child in self.children(node).unwrap_or(&[]) {
            if self.state(child, walk) != Check::On {
                state = Check::Partial;
            }
        }
        walk.states.insert(&node.path, state);
        state
    }

    /// The object rows. A name filter keeps matching branches, opened.
    pub(crate) fn rows(
        &self,
        hidden: &'a TreeVisibility,
        expanded: &'a HashSet<String>,
        query: &str,
    ) -> Vec<NodeRow> {
        let mut walk = Walk {
            hidden: Hidden::of(hidden),
            expanded,
            filtering: !query.trim().is_empty(),
            needle: Needle::new(query),
            matched: HashMap::new(),
            states: HashMap::new(),
        };
        let mut out = Vec::new();
        let root = self.tree.children(self.connection_id, "").unwrap_or(&[]);
        self.emit(root, 0, None, &mut walk, &mut out);
        out
    }

    fn emit(
        &self,
        nodes: &'a [TreeNode],
        depth: usize,
        hidden_ancestor: Option<&str>,
        walk: &mut Walk<'a>,
        out: &mut Vec<NodeRow>,
    ) {
        for node in nodes {
            if walk.filtering && !self.matches(node, walk) {
                continue;
            }
            let children = self.children(node);
            let blocked = if walk.hidden.kinds.contains(node.kind.as_str()) {
                Some(Blocked::Kind)
            } else {
                hidden_ancestor.map(|name| Blocked::Ancestor(name.to_owned()))
            };
            let state = if hidden_ancestor.is_some() {
                Check::Off
            } else {
                self.state(node, walk)
            };
            out.push(NodeRow {
                path: node.path.clone(),
                name: node.name.clone(),
                kind: node.kind.clone(),
                depth,
                has_children: !self.leaf(node) && node.has_children,
                child_count: children.map_or(0, <[TreeNode]>::len),
                state,
                blocked,
            });
            let open = walk.filtering || walk.expanded.contains(&node.path);
            if let Some(children) = children.filter(|_| open) {
                let below = if walk.hidden.own(node) {
                    Some(node.name.as_str())
                } else {
                    hidden_ancestor
                };
                self.emit(children, depth + 1, below, walk, out);
            }
        }
    }
}

/// The set as hash sets: a tree asks it once per node.
struct Hidden<'a> {
    kinds: HashSet<&'a str>,
    paths: HashSet<&'a str>,
}

impl<'a> Hidden<'a> {
    fn of(visibility: &'a TreeVisibility) -> Self {
        Self {
            kinds: visibility.hidden_kinds.iter().map(String::as_str).collect(),
            paths: visibility.hidden_paths.iter().map(String::as_str).collect(),
        }
    }

    fn own(&self, node: &TreeNode) -> bool {
        self.kinds.contains(node.kind.as_str()) || self.paths.contains(node.path.as_str())
    }
}

/// One pass over the cached tree; what a subtree answered is kept.
struct Walk<'a> {
    hidden: Hidden<'a>,
    expanded: &'a HashSet<String>,
    filtering: bool,
    needle: Needle,
    matched: HashMap<&'a str, bool>,
    states: HashMap<&'a str, Check>,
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
