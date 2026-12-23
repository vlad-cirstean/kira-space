//! Expansion across partial rebuilds, and tips that run ahead of the loaded rows.

use super::*;
use crate::graph::RowKind;
use crate::store::CommitRecord;

fn sha(n: u32) -> String {
    format!("{n:040x}")
}

fn commit(n: u32, parents: &[u32]) -> CommitRecord {
    CommitRecord {
        sha: sha(n),
        parents: parents.iter().map(|&p| sha(p)).collect(),
        subject: format!("c{n}"),
        ..CommitRecord::default()
    }
}

fn tip(n: u32, key: &str) -> TipRef {
    TipRef {
        sha: sha(n),
        key: key.into(),
        label: key.into(),
    }
}

fn main(n: u32) -> TipRef {
    tip(n, "branch:main")
}

fn side(n: u32) -> TipRef {
    tip(n, "ref:side")
}

fn loaded(with_head: bool) -> CommitStore {
    let mut records = Vec::new();
    if with_head {
        records.push(commit(99, &[0]));
    }
    for base in [0, 10] {
        records.extend((base..base + 4).map(|n| commit(n, &[n + 1])));
        records.push(commit(base + 4, &[]));
    }
    let mut store = CommitStore::default();
    store.append_records(&records);
    store
}

fn build(tips: Vec<TipRef>, store: &CommitStore) -> GraphOrder {
    let mut order = GraphOrder::default();
    order.set_collapse(true);
    order.set_tips(tips);
    order.rebuild(store);
    order
}

#[test]
fn an_expanded_group_survives_while_its_rows_are_not_loaded() {
    let mut order = GraphOrder::default();
    order.set_collapse(true);
    order.set_tips(vec![tip(0, "main"), tip(1, "old")]);
    order.toggle_group("old");
    let mut store = CommitStore::default();
    store.append_records(&[commit(0, &[])]);
    order.rebuild(&store);
    store.append_records(&[
        commit(1, &[2]),
        commit(2, &[3]),
        commit(3, &[4]),
        commit(4, &[]),
    ]);
    order.rebuild(&store);
    assert_eq!(order.plan().len(), 5);
}

#[test]
fn a_tip_past_the_loaded_history_keeps_its_old_sha() {
    let store = loaded(false);
    let mut order = build(vec![main(0), side(10)], &store);
    let before = order.plan().len();
    order.set_tips(vec![main(99), side(10)]);
    order.rebuild(&store);
    assert_eq!(order.plan().len(), before);
    assert_eq!(order.plan().entry(4).kind, RowKind::Commit);
    let rewalked = loaded(true);
    order.rebuild(&rewalked);
    assert_eq!(
        Some(order.plan().entry(0).store_row),
        rewalked.row_of_sha(&sha(99))
    );

    let mut order = build(vec![main(0), side(10)], &store);
    order.set_tips(vec![main(0), side(77)]);
    order.rebuild(&store);
    let row = store.row_of_sha(&sha(12)).expect("loaded");
    let plan = order.plan();
    assert_eq!(plan.group_key(plan.containing_display_row(row)), "ref:side");

    let mut order = build(vec![tip(0, "detached:a")], &store);
    let before = order.plan().len();
    order.set_tips(vec![tip(99, "detached:b")]);
    order.rebuild(&store);
    assert_eq!(order.plan().len(), before);
    assert_eq!(order.plan().entry(0).kind, RowKind::Commit);

    let order = build(vec![main(0), side(88)], &store);
    assert_eq!(order.plan().entry(0).store_row, 0);
}
