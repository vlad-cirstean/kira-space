//! The pure half of the changed-files tree: filter, natural order, chain-compacted folders and the
//! rows an expanded set shows.

use std::collections::{BTreeMap, HashSet};

use kira_i18n::collate::natural_cmp;
use kira_wire::porcelain::FileChange;

/// One row of the list: `file` indexes the unfiltered files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Dir {
        /// A collapsed chain reads `src/main/java`, not `src`.
        name: String,
        /// Identity for expand and collapse.
        path: String,
        depth: usize,
        expanded: bool,
        files: usize,
    },
    File {
        file: usize,
        depth: usize,
    },
}

impl Row {
    pub fn depth(&self) -> usize {
        match self {
            Self::Dir { depth, .. } | Self::File { depth, .. } => *depth,
        }
    }
}

#[derive(Debug, Default)]
struct Dir {
    name: String,
    dirs: BTreeMap<String, Dir>,
    files: Vec<usize>,
}

/// The files whose path holds `filter`, ignoring case; an empty filter keeps all.
pub fn filtered(files: &[FileChange], filter: &str) -> Vec<usize> {
    let needle = needle(filter);
    (0..files.len())
        .filter(|&at| matches(&files[at].path, &needle))
        .collect()
}

pub(crate) fn needle(filter: &str) -> String {
    filter.trim().to_lowercase()
}

pub(crate) fn matches(path: &str, needle: &str) -> bool {
    needle.is_empty() || path.to_lowercase().contains(needle)
}

pub use kira_core::text::base_name;

pub fn dir_name(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Flat mode: by full path, the order a fully expanded tree visits its leaves.
pub fn flat_rows(files: &[FileChange], shown: &[usize]) -> Vec<Row> {
    let mut order = shown.to_vec();
    order.sort_by(|&a, &b| natural_cmp(&files[a].path, &files[b].path));
    order
        .into_iter()
        .map(|file| Row::File { file, depth: 0 })
        .collect()
}

/// Tree mode: folders first, each level in natural order; a folder's rows only when `collapsed`
/// does not hold it.
pub fn tree_rows(files: &[FileChange], shown: &[usize], collapsed: &HashSet<String>) -> Vec<Row> {
    let mut root = Dir::default();
    for &at in shown {
        let mut node = &mut root;
        let mut parts = files[at].path.split('/').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                break;
            }
            node = node.dirs.entry(part.to_owned()).or_insert_with(|| Dir {
                name: part.to_owned(),
                ..Dir::default()
            });
        }
        node.files.push(at);
    }
    let mut out = Vec::new();
    walk(files, root, "", 0, collapsed, &mut out);
    out
}

fn count(dir: &Dir) -> usize {
    dir.files.len() + dir.dirs.values().map(count).sum::<usize>()
}

fn walk(
    files: &[FileChange],
    dir: Dir,
    prefix: &str,
    depth: usize,
    collapsed: &HashSet<String>,
    out: &mut Vec<Row>,
) {
    let mut dirs: Vec<Dir> = dir.dirs.into_values().collect();
    dirs.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    for mut child in dirs {
        let join = |name: &str| {
            if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            }
        };
        let mut path = join(&child.name);
        // No files of its own and one folder: the folder folds into this row.
        while child.files.is_empty() && child.dirs.len() == 1 {
            let Some(only) = child.dirs.pop_first().map(|(_, only)| only) else {
                break;
            };
            path = format!("{path}/{}", only.name);
            child = Dir {
                name: format!("{}/{}", child.name, only.name),
                ..only
            };
        }
        let expanded = !collapsed.contains(&path);
        out.push(Row::Dir {
            name: child.name.clone(),
            path: path.clone(),
            depth,
            expanded,
            files: count(&child),
        });
        if expanded {
            walk(files, child, &path, depth + 1, collapsed, out);
        }
    }
    let mut leaves = dir.files;
    leaves.sort_by(|&a, &b| natural_cmp(base_name(&files[a].path), base_name(&files[b].path)));
    out.extend(leaves.into_iter().map(|file| Row::File { file, depth }));
}

/// The folders to open so that `path` shows.
pub fn ancestors(rows_path: &str) -> impl Iterator<Item = &str> {
    rows_path
        .match_indices('/')
        .map(move |(at, _)| &rows_path[..at])
}

/// A rename or copy with the folders both sides share cut off; file names never fold away.
pub fn rename_display(change: &FileChange) -> Option<(String, String)> {
    let original = change.original_path.as_deref()?;
    let from: Vec<&str> = original.split('/').collect();
    let to: Vec<&str> = change.path.split('/').collect();
    let shared = from
        .iter()
        .zip(&to)
        .take(from.len().min(to.len()).saturating_sub(1))
        .take_while(|(a, b)| a == b)
        .count();
    Some((from[shared..].join("/"), to[shared..].join("/")))
}

/// How far a file of a reviewed branch has been read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Attention {
    #[default]
    Unreviewed,
    Partial,
    Reviewed,
    /// Reviewed, then changed.
    Changed,
}

impl Attention {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unreviewed => "unreviewed",
            Self::Partial => "partial",
            Self::Reviewed => "reviewed",
            Self::Changed => "changed",
        }
    }

    /// Whether ticking the box marks the file reviewed, and not unreviewed.
    pub fn marks_on_toggle(self) -> bool {
        matches!(self, Self::Unreviewed | Self::Changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kira_wire::porcelain::FileChangeKind;

    fn file(path: &str) -> FileChange {
        FileChange {
            path: path.to_owned(),
            kind: FileChangeKind::MODIFIED,
            ..FileChange::default()
        }
    }

    fn names(files: &[FileChange], rows: &[Row]) -> Vec<(String, usize)> {
        rows.iter()
            .map(|row| match row {
                Row::Dir { name, depth, .. } => (format!("{name}/"), *depth),
                Row::File { file, depth } => (files[*file].path.clone(), *depth),
            })
            .collect()
    }

    #[test]
    fn folders_come_first_and_a_collapsed_one_hides_its_rows() {
        let files = [file("src/a.ts"), file("src/nested/b.ts"), file("README.md")];
        let shown = filtered(&files, "");
        let collapsed = HashSet::from(["src/nested".to_owned()]);
        let rows = tree_rows(&files, &shown, &collapsed);
        let want = [
            ("src/", 0),
            ("nested/", 1),
            ("src/a.ts", 1),
            ("README.md", 0),
        ];
        assert_eq!(
            names(&files, &rows),
            want.map(|(n, d)| (n.to_owned(), d)).to_vec()
        );
    }

    #[test]
    fn a_chain_of_single_folders_is_one_row() {
        let files = [
            file("a/b/c/x.go"),
            file("a/b/c/y10.go"),
            file("a/b/c/y9.go"),
        ];
        let rows = tree_rows(&files, &filtered(&files, ""), &HashSet::new());
        assert_eq!(
            rows[0],
            Row::Dir {
                name: "a/b/c".into(),
                path: "a/b/c".into(),
                depth: 0,
                expanded: true,
                files: 3,
            }
        );
        assert_eq!(names(&files, &rows)[2].0, "a/b/c/y9.go");
    }

    #[test]
    fn the_filter_keeps_original_indexes() {
        let files = [file("one.rs"), file("dir/Two.rs")];
        assert_eq!(filtered(&files, "  two "), [1]);
    }

    #[test]
    fn a_rename_shows_from_the_first_folder_that_differs() {
        let mut change = file("src/new/name.rs");
        change.original_path = Some("src/old/name.rs".into());
        assert_eq!(
            rename_display(&change),
            Some(("old/name.rs".into(), "new/name.rs".into()))
        );
        change.original_path = Some("src/new/name.rs".into());
        assert_eq!(
            rename_display(&change),
            Some(("name.rs".into(), "name.rs".into()))
        );
    }
}
