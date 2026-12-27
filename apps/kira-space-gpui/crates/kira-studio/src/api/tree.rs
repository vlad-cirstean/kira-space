//! The collections tree as rows, and which of them are selected.

use std::collections::{BTreeSet, HashMap};

use kira_core::behaviour::query::matches_query;
use kira_wire::bridge::CollectionSummary;
use kira_wire::model::CollectionItem;

use super::order::{Picked, RowKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub key: String,
    pub kind: RowKind,
    pub id: String,
    pub collection_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub grpc: bool,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    /// The row itself matches the search.
    pub matched: bool,
}

impl Row {
    pub fn picked(&self) -> Picked {
        Picked {
            kind: self.kind,
            id: self.id.clone(),
            collection_id: self.collection_id.clone(),
        }
    }
}

pub fn collection_key(id: &str) -> String {
    format!("c:{id}")
}

pub fn item_key(id: &str) -> String {
    format!("i:{id}")
}

type Children<'a> = HashMap<(&'a str, Option<&'a str>), Vec<&'a CollectionItem>>;

fn children(items: &[CollectionItem]) -> Children<'_> {
    let mut index = Children::new();
    for item in items {
        index
            .entry((item.collection_id.as_str(), item.parent_id.as_deref()))
            .or_default()
            .push(item);
    }
    for bucket in index.values_mut() {
        bucket.sort_by_key(|item| item.sort_order);
    }
    index
}

struct Walk<'a> {
    children: Children<'a>,
    expanded: &'a BTreeSet<String>,
    /// Lower-cased; empty is no search.
    query: &'a str,
    rows: Vec<Row>,
}

impl<'a> Walk<'a> {
    fn matches(&self, name: &str, url: &str) -> bool {
        !self.query.is_empty()
            && (matches_query(name, self.query) || matches_query(url, self.query))
    }

    fn below(&self, collection: &'a str, parent: Option<&'a str>) -> &[&'a CollectionItem] {
        self.children
            .get(&(collection, parent))
            .map_or(&[], Vec::as_slice)
    }

    fn subtree_matches(&self, item: &'a CollectionItem) -> bool {
        self.matches(&item.name, &item.url)
            || (item.kind != "request"
                && self
                    .below(&item.collection_id, Some(&item.id))
                    .iter()
                    .any(|child| self.subtree_matches(child)))
    }

    fn push(&mut self, collection: &'a str, parent: Option<&'a str>, depth: usize) {
        for item in self.below(collection, parent).to_vec() {
            if !self.query.is_empty() && !self.subtree_matches(item) {
                continue;
            }
            let kind = if item.kind == "folder" {
                RowKind::Folder
            } else {
                RowKind::Request
            };
            let key = item_key(&item.id);
            let has_children =
                kind == RowKind::Folder && !self.below(collection, Some(&item.id)).is_empty();
            // A search draws every ancestor of a hit open and leaves the stored set alone.
            let expanded = !self.query.is_empty() || self.expanded.contains(&key);
            self.rows.push(Row {
                key,
                kind,
                id: item.id.clone(),
                collection_id: item.collection_id.clone(),
                parent_id: item.parent_id.clone(),
                name: item.name.clone(),
                method: item.method.clone(),
                url: item.url.clone(),
                grpc: item.protocol == "grpc",
                depth,
                has_children,
                expanded,
                matched: self.matches(&item.name, &item.url),
            });
            if kind == RowKind::Folder && expanded {
                self.push(collection, Some(&item.id), depth + 1);
            }
        }
    }
}

/// The visible rows, in draw order. `query` is lower-cased and trimmed.
pub fn rows(
    collections: &[CollectionSummary],
    items: &[CollectionItem],
    expanded: &BTreeSet<String>,
    query: &str,
) -> Vec<Row> {
    let mut walk = Walk {
        children: children(items),
        expanded,
        query,
        rows: Vec::new(),
    };
    for collection in collections {
        let below = walk.below(&collection.id, None);
        let matched = walk.matches(&collection.name, "");
        if !query.is_empty() && !matched && !below.iter().any(|c| walk.subtree_matches(c)) {
            continue;
        }
        let has_children = !below.is_empty();
        let key = collection_key(&collection.id);
        let open = !query.is_empty() || expanded.contains(&key);
        walk.rows.push(Row {
            key,
            kind: RowKind::Collection,
            id: collection.id.clone(),
            collection_id: collection.id.clone(),
            parent_id: None,
            name: collection.name.clone(),
            method: String::new(),
            url: String::new(),
            grpc: false,
            depth: 0,
            has_children,
            expanded: open,
            matched,
        });
        if open {
            walk.push(&collection.id, None, 1);
        }
    }
    walk.rows
}

/// Every item id a delete of `row` also removes, `row`'s own included.
pub fn subtree_ids(row: &Picked, items: &[CollectionItem]) -> Vec<String> {
    match row.kind {
        RowKind::Request => vec![row.id.clone()],
        RowKind::Collection => items
            .iter()
            .filter(|i| i.collection_id == row.id)
            .map(|i| i.id.clone())
            .collect(),
        RowKind::Folder => {
            let index = children(items);
            let mut ids = vec![row.id.clone()];
            let mut at = 0;
            while at < ids.len() {
                let below: Vec<String> = index
                    .get(&(row.collection_id.as_str(), Some(ids[at].as_str())))
                    .map(|below| below.iter().map(|i| i.id.clone()).collect())
                    .unwrap_or_default();
                ids.extend(below);
                at += 1;
            }
            ids
        }
    }
}

/// The keys to expand so that a row under `parent` of a collection shows.
pub fn reveal_keys(
    collection_id: &str,
    parent: Option<&str>,
    items: &[CollectionItem],
) -> Vec<String> {
    let by_id: HashMap<&str, &CollectionItem> = items.iter().map(|i| (i.id.as_str(), i)).collect();
    let mut keys = vec![collection_key(collection_id)];
    let mut cursor = parent;
    while let Some(item) = cursor.and_then(|id| by_id.get(id)) {
        keys.push(item_key(&item.id));
        cursor = item.parent_id.as_deref();
    }
    keys
}

/// Which rows are selected. `order` is the visible keys, so a range covers only rows in sight.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    /// The row single-target actions read, and the list's stop.
    focus: Option<String>,
    /// Where a Shift range starts.
    anchor: Option<String>,
    keys: BTreeSet<String>,
}

impl Selection {
    pub fn contains(&self, key: &str) -> bool {
        self.keys.contains(key)
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn focus(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    pub fn only(&mut self, key: &str) {
        self.focus = Some(key.to_owned());
        self.anchor = Some(key.to_owned());
        self.keys = BTreeSet::from([key.to_owned()]);
    }

    pub fn toggle(&mut self, key: &str) {
        self.anchor = Some(key.to_owned());
        if self.keys.remove(key) {
            if self.focus.as_deref() == Some(key) {
                self.focus = self.keys.iter().next_back().cloned();
            }
            return;
        }
        self.keys.insert(key.to_owned());
        self.focus = Some(key.to_owned());
    }

    /// Shift: the range from the anchor to `key`; `additive` keeps what is selected.
    pub fn extend(&mut self, key: &str, order: &[&str], additive: bool) {
        let start = self
            .anchor
            .as_deref()
            .or(self.focus.as_deref())
            .unwrap_or(key);
        let (from, to) = (
            order.iter().position(|k| *k == start),
            order.iter().position(|k| *k == key),
        );
        let (Some(from), Some(to)) = (from, to) else {
            self.only(key);
            return;
        };
        if !additive {
            self.keys.clear();
        }
        self.keys.extend(
            order[from.min(to)..=from.max(to)]
                .iter()
                .map(|k| (*k).to_owned()),
        );
        self.focus = Some(key.to_owned());
        self.anchor.get_or_insert_with(|| key.to_owned());
    }

    pub fn all(&mut self, order: &[&str]) {
        let Some(first) = order.first() else { return };
        self.keys = order.iter().map(|k| (*k).to_owned()).collect();
        if !self.focus.as_ref().is_some_and(|f| self.keys.contains(f)) {
            self.focus = Some((*first).to_owned());
        }
        if self.anchor.is_none() {
            self.anchor.clone_from(&self.focus);
        }
    }

    pub fn many(&mut self, keys: Vec<String>) {
        self.focus = keys.first().cloned();
        self.anchor.clone_from(&self.focus);
        self.keys = keys.into_iter().collect();
    }

    pub fn collapse_to_focus(&mut self) {
        if let Some(focus) = self.focus.clone() {
            self.only(&focus);
        }
    }

    /// Rows that left the visible list leave the set, so no bulk action reaches an unseen row.
    pub fn drop_gone(&mut self, gone: &BTreeSet<String>) {
        if gone.is_empty() {
            return;
        }
        self.keys.retain(|k| !gone.contains(k));
        if self.anchor.as_ref().is_some_and(|a| gone.contains(a)) {
            self.anchor = None;
        }
        if self.focus.as_ref().is_some_and(|f| gone.contains(f)) {
            self.focus = self.keys.iter().next().cloned();
        }
        if self.anchor.is_none() {
            self.anchor.clone_from(&self.focus);
        }
    }
}
