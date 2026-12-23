//! The visible rows of a tree for a set of expanded keys.

use std::collections::HashSet;

use gpui::SharedString;

#[derive(Clone, Debug)]
pub struct TreeNode {
    pub key: SharedString,
    pub label: SharedString,
    pub icon: Option<SharedString>,
    pub disabled: bool,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon: None,
            disabled: false,
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn children(mut self, children: Vec<TreeNode>) -> Self {
        self.children = children;
        self
    }
}

#[derive(Clone, Debug)]
pub struct TreeRow {
    pub key: SharedString,
    pub label: SharedString,
    pub icon: Option<SharedString>,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub disabled: bool,
}

/// Pre-order rows; a collapsed group hides its descendants.
pub fn flatten(nodes: &[TreeNode], expanded: &HashSet<SharedString>) -> Vec<TreeRow> {
    fn walk(
        nodes: &[TreeNode],
        depth: usize,
        expanded: &HashSet<SharedString>,
        out: &mut Vec<TreeRow>,
    ) {
        for node in nodes {
            let open = !node.children.is_empty() && expanded.contains(&node.key);
            out.push(TreeRow {
                key: node.key.clone(),
                label: node.label.clone(),
                icon: node.icon.clone(),
                depth,
                has_children: !node.children.is_empty(),
                expanded: open,
                disabled: node.disabled,
            });
            if open {
                walk(&node.children, depth + 1, expanded, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(nodes, 0, expanded, &mut out);
    out
}

/// The keys to expand so that `target` shows: every ancestor group.
pub fn reveal(nodes: &[TreeNode], target: &str) -> Vec<SharedString> {
    fn path(nodes: &[TreeNode], target: &str, trail: &mut Vec<SharedString>) -> bool {
        for node in nodes {
            if node.key == target {
                return true;
            }
            trail.push(node.key.clone());
            if path(&node.children, target, trail) {
                return true;
            }
            trail.pop();
        }
        false
    }
    let mut trail = Vec::new();
    if path(nodes, target, &mut trail) {
        trail
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<TreeNode> {
        vec![
            TreeNode::new("a", "a").children(vec![
                TreeNode::new("a1", "a1").children(vec![TreeNode::new("a1x", "a1x")]),
                TreeNode::new("a2", "a2"),
            ]),
            TreeNode::new("b", "b"),
        ]
    }

    #[test]
    fn collapsed_groups_hide_descendants() {
        let open: HashSet<SharedString> = ["a".into()].into_iter().collect();
        let keys: Vec<_> = flatten(&sample(), &open)
            .into_iter()
            .map(|r| (r.key.to_string(), r.depth))
            .collect();
        assert_eq!(
            keys,
            [
                ("a".into(), 0),
                ("a1".into(), 1),
                ("a2".into(), 1),
                ("b".into(), 0)
            ]
        );
    }

    #[test]
    fn reveal_names_every_ancestor() {
        assert_eq!(reveal(&sample(), "a1x"), ["a", "a1"]);
        assert!(reveal(&sample(), "b").is_empty());
        assert!(reveal(&sample(), "missing").is_empty());
    }
}
