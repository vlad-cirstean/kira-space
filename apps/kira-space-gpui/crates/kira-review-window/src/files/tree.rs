//! Tree nodes of the worktree: the listed folders, or the name filter's hits under theirs.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

use gpui::SharedString;
use kira_i18n::collate::natural_cmp;
use kira_ui::tokens::colours;
use kira_ui::tree::{NodeExtra, TreeNode};
use kira_wire::codeworkspace::FileEntry;
use kira_wire::filesearch::FoundPath;

/// Git status by path, `A`, `M`, `D` or `?`.
pub(super) type Status = BTreeMap<String, String>;

fn by_kind(a_dir: bool, a: &str, b_dir: bool, b: &str) -> Ordering {
    b_dir.cmp(&a_dir).then_with(|| natural_cmp(a, b))
}

/// One row; a folder wears its glyph by whether it is open.
fn node(path: &str, name: &str, dir: bool, open: bool, status: &Status) -> TreeNode {
    let badge = status.get(path);
    let mut data: Vec<(&'static str, SharedString)> = vec![("path", path.to_owned().into())];
    if let Some(code) = badge {
        data.push(("status", code.clone().into()));
    }
    let colour = badge.and_then(|code| match code.as_str() {
        "A" => Some(colours::OK),
        "M" => Some(colours::WARN),
        "D" => Some(colours::ERROR),
        "?" => Some(colours::FG_MUTED),
        _ => None,
    });
    let extra = NodeExtra {
        group: dir,
        file_icon: (!dir).then(|| path.to_owned().into()),
        data,
        colour,
        struck: badge.is_some_and(|code| code == "D"),
    };
    let node = TreeNode::new(path.to_owned(), name.to_owned()).extra(extra);
    if dir {
        node.icon(if open { "folder-opened" } else { "folder" })
    } else {
        node
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// The nodes of the folder `dir`, `""` the root, with each open folder's listing under it.
/// `listings` holds each listing already sorted by [`sort`].
pub(super) fn listed(
    listings: &HashMap<String, Vec<FileEntry>>,
    open: &dyn Fn(&str) -> bool,
    status: &Status,
    dir: &str,
) -> Vec<TreeNode> {
    let Some(entries) = listings.get(dir) else {
        return Vec::new();
    };
    entries
        .iter()
        .map(|entry| {
            let path = join(dir, &entry.name);
            let expanded = entry.dir && open(&path);
            let row = node(&path, &entry.name, entry.dir, expanded, status);
            if expanded {
                row.children(listed(listings, open, status, &path))
            } else {
                row
            }
        })
        .collect()
}

/// Folders first, then names in natural order.
pub(super) fn sort(entries: &mut [FileEntry]) {
    entries.sort_by(|a, b| by_kind(a.dir, &a.name, b.dir, &b.name));
}

#[derive(Default)]
struct Found {
    dir: bool,
    children: BTreeMap<String, Found>,
}

/// The name filter's hits under their folders, and the folders to show open.
pub(super) fn found(paths: &[FoundPath], status: &Status) -> (Vec<TreeNode>, Vec<SharedString>) {
    let mut root = Found::default();
    for hit in paths {
        let mut at = &mut root;
        let mut parts = hit.path.split('/').peekable();
        while let Some(part) = parts.next() {
            at = at.children.entry(part.to_owned()).or_default();
            at.dir |= parts.peek().is_some() || hit.dir;
        }
    }
    fn walk(at: &Found, dir: &str, status: &Status, open: &mut Vec<SharedString>) -> Vec<TreeNode> {
        let mut names: Vec<(&String, &Found)> = at.children.iter().collect();
        names.sort_by(|a, b| by_kind(a.1.dir, a.0, b.1.dir, b.0));
        names
            .into_iter()
            .map(|(name, child)| {
                let path = join(dir, name);
                let expanded = !child.children.is_empty();
                if expanded {
                    open.push(path.clone().into());
                }
                let row = node(&path, name, child.dir, expanded, status);
                row.children(walk(child, &path, status, open))
            })
            .collect()
    }
    let mut open = Vec::new();
    let nodes = walk(&root, "", status, &mut open);
    (nodes, open)
}
