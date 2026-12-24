//! Drop rules of the collections tree: zones, rows their ancestor carries, and where a drop lands.

use std::collections::{HashMap, HashSet};

use kira_wire::bridge::CollectionsMoveItemsArgs;
use kira_wire::model::CollectionItem;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Collection,
    Folder,
    Request,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Before,
    Into,
    After,
}

/// Which side of a collection a dragged collection lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Before,
    After,
}

/// A selected tree row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picked {
    pub kind: RowKind,
    pub id: String,
    pub collection_id: String,
}

/// The row items are dragged over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<'a> {
    Collection(&'a str),
    Item(&'a str),
}

/// The zone under the pointer, `fraction` its height from the row top. `open_with_children` is an
/// expanded folder that shows children, whose next row is its first child. While a search filters
/// the tree only `Into` is allowed.
pub fn zone_for(
    kind: RowKind,
    open_with_children: bool,
    fraction: f32,
    searching: bool,
) -> Option<Zone> {
    match kind {
        RowKind::Collection => Some(Zone::Into),
        RowKind::Folder if searching => Some(Zone::Into),
        RowKind::Request if searching => None,
        RowKind::Request if fraction < 0.5 => Some(Zone::Before),
        RowKind::Request => Some(Zone::After),
        RowKind::Folder if fraction < 0.25 => Some(Zone::Before),
        RowKind::Folder if fraction >= 0.75 && !open_with_children => Some(Zone::After),
        RowKind::Folder => Some(Zone::Into),
    }
}

type ById<'a> = HashMap<&'a str, &'a CollectionItem>;

fn by_id(items: &[CollectionItem]) -> ById<'_> {
    items.iter().map(|item| (item.id.as_str(), item)).collect()
}

fn has_ancestor_in(item: &CollectionItem, set: &HashSet<&str>, by_id: &ById<'_>) -> bool {
    let mut parent = item.parent_id.as_deref();
    while let Some(id) = parent {
        if set.contains(id) {
            return true;
        }
        parent = by_id.get(id).and_then(|p| p.parent_id.as_deref());
    }
    false
}

/// `rows` without those a selected ancestor already carries, in the same order.
pub fn topmost(rows: &[Picked], items: &[CollectionItem]) -> Vec<Picked> {
    let by_id = by_id(items);
    let ids = |collections: bool| -> HashSet<&str> {
        rows.iter()
            .filter(|r| (r.kind == RowKind::Collection) == collections)
            .map(|r| r.id.as_str())
            .collect()
    };
    let (collections, picked) = (ids(true), ids(false));
    rows.iter()
        .filter(|row| {
            row.kind == RowKind::Collection
                || (!collections.contains(row.collection_id.as_str())
                    && by_id
                        .get(row.id.as_str())
                        .is_none_or(|item| !has_ancestor_in(item, &picked, &by_id)))
        })
        .cloned()
        .collect()
}

/// The items directly under `parent_id` of a collection, in stored order.
pub fn siblings<'a>(
    items: &'a [CollectionItem],
    collection_id: &str,
    parent_id: Option<&str>,
) -> Vec<&'a CollectionItem> {
    let mut out: Vec<_> = items
        .iter()
        .filter(|i| i.collection_id == collection_id && i.parent_id.as_deref() == parent_id)
        .collect();
    out.sort_by_key(|i| i.sort_order);
    out
}

/// `set` holds `place.item_ids`.
fn is_noop(
    place: &CollectionsMoveItemsArgs,
    set: &HashSet<&str>,
    by_id: &ById<'_>,
    items: &[CollectionItem],
) -> bool {
    let stays = place.item_ids.iter().all(|id| {
        by_id.get(id.as_str()).is_some_and(|item| {
            item.collection_id == place.collection_id && item.parent_id == place.parent_id
        })
    });
    if !stays {
        return false;
    }
    let current: Vec<&str> = siblings(items, &place.collection_id, place.parent_id.as_deref())
        .into_iter()
        .map(|i| i.id.as_str())
        .collect();
    let moved: Vec<&str> = place.item_ids.iter().map(String::as_str).collect();
    let mut result = Vec::with_capacity(current.len());
    let mut placed = false;
    for &id in current.iter().filter(|id| !set.contains(*id)) {
        if place.before_id.as_deref() == Some(id) {
            result.extend_from_slice(&moved);
            placed = true;
        }
        result.push(id);
    }
    if !placed {
        result.extend_from_slice(&moved);
    }
    result == current
}

/// The move that drops `moved` (topmost ids, tree order) on `target`; `None` when refused: onto a
/// moved item or descendant, into a request, or a move that changes nothing.
pub fn placement_for(
    target: Target<'_>,
    zone: Zone,
    moved: &[String],
    items: &[CollectionItem],
) -> Option<CollectionsMoveItemsArgs> {
    let by_id = by_id(items);
    let set: HashSet<&str> = moved.iter().map(String::as_str).collect();
    let (collection_id, parent_id, before_id) = match target {
        Target::Collection(id) => {
            if zone != Zone::Into {
                return None;
            }
            (id.to_owned(), None, None)
        }
        Target::Item(id) => {
            let item = *by_id.get(id)?;
            if set.contains(id) || has_ancestor_in(item, &set, &by_id) {
                return None;
            }
            if zone == Zone::Into {
                if item.kind != "folder" {
                    return None;
                }
                (item.collection_id.clone(), Some(item.id.clone()), None)
            } else {
                let siblings = siblings(items, &item.collection_id, item.parent_id.as_deref());
                let at = siblings.iter().position(|s| s.id == item.id)?
                    + usize::from(zone == Zone::After);
                let before = siblings
                    .iter()
                    .skip(at)
                    .find(|s| !set.contains(s.id.as_str()))
                    .map(|s| s.id.clone());
                (item.collection_id.clone(), item.parent_id.clone(), before)
            }
        }
    };
    let place = CollectionsMoveItemsArgs {
        item_ids: moved.to_vec(),
        collection_id,
        parent_id,
        before_id,
    };
    (!is_noop(&place, &set, &by_id, items)).then_some(place)
}

/// The collection ids after `moved` land on `edge` of `target`; `None` when the target is moved or
/// nothing changes.
pub fn collection_order_for(
    order: &[String],
    moved: &[String],
    target: &str,
    edge: Edge,
) -> Option<Vec<String>> {
    if moved.iter().any(|id| id == target) || !order.iter().any(|id| id == target) {
        return None;
    }
    let (block, mut result): (Vec<String>, Vec<String>) =
        order.iter().cloned().partition(|id| moved.contains(id));
    if block.is_empty() {
        return None;
    }
    let at = result.iter().position(|id| id == target)? + usize::from(edge == Edge::After);
    result.splice(at..at, block);
    (result != order).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(
        id: &str,
        kind: &str,
        parent: Option<&str>,
        sort_order: i64,
        collection: &str,
    ) -> CollectionItem {
        CollectionItem {
            id: id.to_owned(),
            collection_id: collection.to_owned(),
            parent_id: parent.map(str::to_owned),
            kind: kind.to_owned(),
            name: id.to_owned(),
            sort_order,
            ..CollectionItem::default()
        }
    }

    /// c1: F (a, G (g1)), b, c. c2: d.
    fn items() -> Vec<CollectionItem> {
        vec![
            item("F", "folder", None, 0, "c1"),
            item("a", "request", Some("F"), 0, "c1"),
            item("G", "folder", Some("F"), 1, "c1"),
            item("g1", "request", Some("G"), 0, "c1"),
            item("b", "request", None, 1, "c1"),
            item("c", "request", None, 2, "c1"),
            item("d", "request", None, 0, "c2"),
        ]
    }

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|&id| id.to_owned()).collect()
    }

    fn picked(kind: RowKind, id: &str, collection: &str) -> Picked {
        Picked {
            kind,
            id: id.to_owned(),
            collection_id: collection.to_owned(),
        }
    }

    #[test]
    fn zones_split_rows() {
        use RowKind::{Collection, Folder, Request};
        assert_eq!(zone_for(Collection, false, 0.05, false), Some(Zone::Into));
        assert_eq!(zone_for(Request, false, 0.49, false), Some(Zone::Before));
        assert_eq!(zone_for(Request, false, 0.5, false), Some(Zone::After));
        assert_eq!(zone_for(Folder, false, 0.24, false), Some(Zone::Before));
        assert_eq!(zone_for(Folder, false, 0.25, false), Some(Zone::Into));
        assert_eq!(zone_for(Folder, false, 0.74, false), Some(Zone::Into));
        assert_eq!(zone_for(Folder, false, 0.75, false), Some(Zone::After));
        assert_eq!(zone_for(Folder, true, 0.9, false), Some(Zone::Into));
        assert_eq!(zone_for(Folder, true, 0.1, false), Some(Zone::Before));
        assert_eq!(zone_for(Folder, false, 0.1, true), Some(Zone::Into));
        assert_eq!(zone_for(Request, false, 0.1, true), None);
    }

    #[test]
    fn topmost_drops_carried_rows() {
        use RowKind::{Collection, Folder, Request};
        let names =
            |rows: &[Picked]| -> Vec<String> { rows.iter().map(|r| r.id.clone()).collect() };
        let rows = [
            picked(Folder, "F", "c1"),
            picked(Request, "a", "c1"),
            picked(Folder, "G", "c1"),
            picked(Request, "b", "c1"),
        ];
        assert_eq!(names(&topmost(&rows, &items())), ids(&["F", "b"]));
        let rows = [
            picked(Collection, "c1", "c1"),
            picked(Request, "b", "c1"),
            picked(Request, "d", "c2"),
        ];
        assert_eq!(names(&topmost(&rows, &items())), ids(&["c1", "d"]));
    }

    #[test]
    fn placement_lands_or_refuses() {
        let items = items();
        let place = |target, zone, moved: &[&str]| placement_for(target, zone, &ids(moved), &items);
        let at = |target, zone, moved: &[&str]| place(target, zone, moved).map(|p| p.before_id);
        let before = |id: &str| Some(Some(id.to_owned()));

        let into = place(Target::Collection("c2"), Zone::Into, &["b"]).unwrap();
        assert_eq!(
            (into.collection_id.as_str(), into.parent_id, into.before_id),
            ("c2", None, None)
        );
        assert_eq!(at(Target::Item("b"), Zone::Before, &["c"]), before("b"));
        assert_eq!(at(Target::Item("b"), Zone::After, &["a"]), before("c"));
        assert_eq!(at(Target::Item("c"), Zone::After, &["a"]), Some(None));
        let skipped = place(Target::Item("F"), Zone::After, &["b", "a"]).unwrap();
        assert_eq!(
            (skipped.parent_id, skipped.before_id),
            (None, Some("c".to_owned()))
        );
        for (target, zone, moved) in [
            (Target::Item("F"), Zone::Into, &["F"][..]),
            (Target::Item("G"), Zone::Into, &["F"]),
            (Target::Item("g1"), Zone::Before, &["F"]),
            (Target::Item("b"), Zone::Into, &["c"]),
            (Target::Item("c"), Zone::Before, &["b"]),
            (Target::Item("b"), Zone::After, &["b"]),
            (Target::Item("F"), Zone::Into, &["a", "G"]),
        ] {
            assert_eq!(
                place(target, zone, moved),
                None,
                "{target:?} {zone:?} {moved:?}"
            );
        }
        assert!(place(Target::Item("F"), Zone::Before, &["c"]).is_some());
    }

    #[test]
    fn collections_reorder_as_a_block() {
        let order = ids(&["a", "b", "c", "d"]);
        let run =
            |moved: &[&str], target, edge| collection_order_for(&order, &ids(moved), target, edge);
        assert_eq!(
            run(&["d"], "a", Edge::Before),
            Some(ids(&["d", "a", "b", "c"]))
        );
        assert_eq!(
            run(&["a"], "c", Edge::After),
            Some(ids(&["b", "c", "a", "d"]))
        );
        assert_eq!(
            run(&["d", "b"], "a", Edge::Before),
            Some(ids(&["b", "d", "a", "c"]))
        );
        assert_eq!(run(&["b", "c"], "b", Edge::After), None);
        assert_eq!(run(&["b"], "a", Edge::After), None);
        assert_eq!(run(&["a"], "b", Edge::Before), None);
    }
}
