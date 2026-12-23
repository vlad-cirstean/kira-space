//! Branch grouping, per-run collapse and the parent columns a collapsed plan lays out.

use super::*;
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

fn store(records: &[CommitRecord]) -> CommitStore {
    let mut store = CommitStore::default();
    store.append_records(records);
    store
}

fn plan(store: &CommitStore, tips: &[TipRef], collapse: bool, expanded: &[&str]) -> RowPlan {
    let expanded = expanded.iter().map(|k| (*k).to_owned()).collect();
    RowPlan::grouped(store, tips, &expanded, collapse, 1)
}

fn group_of(plan: &RowPlan, row: u32) -> u32 {
    plan.entry(plan.display_row_of(row).expect("shown")).group
}

fn kinds(plan: &RowPlan) -> Vec<RowKind> {
    (0..plan.len()).map(|d| plan.entry(d).kind).collect()
}

fn order_of(plan: &RowPlan) -> Vec<u32> {
    (0..plan.len()).map(|d| plan.entry(d).store_row).collect()
}

/// `main` chains 0, 1, 3 (row 3 the shared root); `feature` is row 2.
#[test]
fn a_shared_ancestor_lands_in_the_first_tip_group_whatever_the_paging() {
    let records = [
        commit(0, &[1]),
        commit(1, &[3]),
        commit(2, &[3]),
        commit(3, &[]),
    ];
    let tips = [tip(0, "main"), tip(2, "feature")];
    let one = store(&records);
    let mut paged = store(&records[..1]);
    paged.append_records(&records[1..3]);
    paged.append_records(&records[3..]);
    let (a, b) = (
        plan(&one, &tips, false, &[]),
        plan(&paged, &tips, false, &[]),
    );
    for row in 0..4 {
        assert_eq!(group_of(&a, row), group_of(&b, row));
    }
    assert_eq!([0, 1, 2, 3].map(|row| group_of(&a, row)), [0, 0, 1, 0]);
    assert_eq!(order_of(&a), [0, 1, 2, 3]);

    let other = store(&[commit(0, &[1]), commit(1, &[])]);
    let other = plan(&other, &[tip(9, "main")], false, &[]);
    assert_eq!([group_of(&other, 0), group_of(&other, 1)], [1, 1]);
    assert_eq!(other.group_key(0), OTHER_GROUP_KEY);
}

/// `main` chains 0, 1, 7; `feature` chains 2 to 7.
fn forked() -> (CommitStore, [TipRef; 2]) {
    let records = [
        commit(0, &[1]),
        commit(1, &[7]),
        commit(2, &[3]),
        commit(3, &[4]),
        commit(4, &[5]),
        commit(5, &[6]),
        commit(6, &[7]),
        commit(7, &[]),
    ];
    (store(&records), [tip(0, "main"), tip(2, "feature")])
}

#[test]
fn a_long_branch_collapses_to_its_tip_and_a_placeholder() {
    let (store, tips) = forked();
    let collapsed = plan(&store, &tips, true, &[]);
    assert_eq!(collapsed.len(), 5);
    let at = collapsed.containing_display_row(4);
    let placeholder = collapsed.entry(at);
    assert_eq!(placeholder.kind, RowKind::Collapsed);
    assert_eq!((placeholder.hidden_count, placeholder.store_row), (4, 3));
    for row in 3..7 {
        assert_eq!(collapsed.display_row_of(row), None);
        assert_eq!(collapsed.containing_display_row(row), at);
    }

    let (offsets, parents) = project_layout_input(&collapsed, &store, store.len());
    let targets = &parents[offsets[at as usize] as usize..offsets[at as usize + 1] as usize];
    assert_eq!(
        targets,
        [collapsed.display_row_of(7).expect("the root") as i32]
    );

    let expanded = plan(&store, &tips, true, &["feature"]);
    assert_eq!(expanded.len(), store.len());
    assert!(!kinds(&expanded).contains(&RowKind::Collapsed));
    for row in [0, 1, 7] {
        assert_eq!(group_of(&collapsed, row), 0);
        assert_eq!(group_of(&expanded, row), 0);
    }
}

#[test]
fn group_zero_and_a_branch_of_three_never_collapse() {
    let three = store(&[
        commit(0, &[4]),
        commit(1, &[2]),
        commit(2, &[3]),
        commit(3, &[4]),
        commit(4, &[]),
    ]);
    let kept = plan(&three, &[tip(0, "main"), tip(1, "feature")], true, &[]);
    assert_eq!(kept.len(), 5);
    let chain = store(&[
        commit(0, &[1]),
        commit(1, &[2]),
        commit(2, &[3]),
        commit(3, &[4]),
        commit(4, &[]),
    ]);
    assert_eq!(plan(&chain, &[tip(0, "main")], true, &[]).len(), 5);
}

/// Branch B's rows form two runs split by three rows of C, which forks elsewhere.
fn interleaved(first: usize, second: usize) -> (CommitStore, [TipRef; 3]) {
    let mut kinds = vec!['M'];
    kinds.extend(std::iter::repeat_n('B', first));
    kinds.extend(['C'; 3]);
    kinds.extend(std::iter::repeat_n('B', second));
    kinds.extend(['C'; 3]);
    kinds.extend(['N', 'R']);
    let m1 = kinds.len() as u32 - 2;
    let root = m1 + 1;
    let records: Vec<CommitRecord> = kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| {
            let next = kinds[i + 1..]
                .iter()
                .position(|k| k == kind)
                .map(|n| (i + 1 + n) as u32);
            match (i, kind) {
                (0, _) => commit(0, &[m1]),
                (_, 'N') => commit(i as u32, &[root]),
                (_, 'R') => commit(i as u32, &[]),
                _ => commit(
                    i as u32,
                    &[next.unwrap_or(if *kind == 'B' { root } else { m1 })],
                ),
            }
        })
        .collect();
    let tips = [tip(0, "main"), tip(1, "b"), tip(1 + first as u32, "c")];
    (store(&records), tips)
}

#[test]
fn each_run_of_a_branch_collapses_on_its_own() {
    let (store, tips) = interleaved(4, 4);
    let collapsed = plan(&store, &tips, true, &[]);
    assert_eq!(collapsed.len(), 1 + 2 + 3 + 2 + 3 + 2);
    let placeholders: Vec<u32> = (0..collapsed.len())
        .filter(|&d| collapsed.entry(d).kind == RowKind::Collapsed)
        .collect();
    assert_eq!(placeholders.len(), 2);
    for d in placeholders {
        assert_eq!(collapsed.entry(d).hidden_count, 3);
        assert_eq!(collapsed.group_key(d), "b");
    }
    let (offsets, parents) = project_layout_input(&collapsed, &store, store.len());
    for d in 0..collapsed.len() as usize {
        for &parent in &parents[offsets[d] as usize..offsets[d + 1] as usize] {
            assert!(parent > d as i32);
        }
    }
    let expanded = plan(&store, &tips, true, &["b"]);
    assert!(!kinds(&expanded).contains(&RowKind::Collapsed));

    let (store, tips) = interleaved(3, 4);
    let one = plan(&store, &tips, true, &[]);
    assert_eq!(one.len(), store.len() - 2);
}

#[test]
fn the_identity_plan_projects_every_link_and_tolerates_a_row_past_the_end() {
    let (store, _) = forked();
    let identity = RowPlan::identity(store.len(), 0);
    let (offsets, parents) = project_layout_input(&identity, &store, store.len());
    assert_eq!(offsets, store.parent_offsets());
    assert_eq!(parents, store.parent_rows());
    assert_eq!(RowPlan::identity(0, 0).display_row_of(0), None);
    assert_eq!(identity.display_row_of(99), None);
}
