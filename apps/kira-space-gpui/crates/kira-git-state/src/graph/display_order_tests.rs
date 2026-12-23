//! Chain, stack and readiness rules, and the order when a fork parent arrives on a later page.

use super::*;
use crate::store::{CommitRecord, CommitStore};

fn order(parents: &[Vec<i32>]) -> Vec<u32> {
    local_topo_order(
        parents.len(),
        |row| &parents[row],
        |row| Some(format!("unresolved-{row}")),
    )
}

fn dag(rows: &[&[i32]]) -> Vec<Vec<i32>> {
    rows.iter().map(|r| r.to_vec()).collect()
}

/// `feat` (f1 f2 f3) and `fix` (x1 x2) fork from m1 and interleave in date order.
const FORK: [&[i32]; 12] = [
    &[7],
    &[2],
    &[3],
    &[4],
    &[5],
    &[10],
    &[8],
    &[9],
    &[10],
    &[10],
    &[11],
    &[],
];

#[test]
fn interleaving_siblings_become_contiguous() {
    assert_eq!(order(&dag(&[&[1], &[2], &[3], &[]])), [0, 1, 2, 3]);
    assert_eq!(order(&dag(&[&[1], &[3], &[3], &[4], &[]])), [0, 1, 2, 3, 4]);
    assert_eq!(order(&dag(&FORK)), [0, 1, 2, 3, 4, 5, 6, 8, 7, 9, 10, 11]);
    let merged = dag(&[&[1], &[3, 2], &[4], &[5], &[6], &[7], &[7], &[8], &[]]);
    assert_eq!(order(&merged), [0, 1, 2, 4, 6, 3, 5, 7, 8]);
    let nested = dag(&[
        &[3],
        &[4],
        &[5],
        &[6],
        &[7],
        &[8],
        &[9],
        &[9],
        &[9],
        &[10],
        &[],
    ]);
    assert_eq!(order(&nested), [0, 1, 2, 5, 8, 4, 7, 3, 6, 9, 10]);
}

#[test]
fn a_fork_parent_loaded_later_gives_the_one_page_order() {
    let sha = |row: i32| format!("{row:040x}");
    let records: Vec<CommitRecord> = FORK
        .iter()
        .enumerate()
        .map(|(row, parents)| CommitRecord {
            sha: sha(row as i32),
            parents: parents.iter().map(|&p| sha(p)).collect(),
            subject: format!("c{row}"),
            ..CommitRecord::default()
        })
        .collect();
    let plan = |store: &CommitStore| {
        local_topo_order(
            store.len() as usize,
            |row| store.parents(row as u32),
            |row| store.parent_sha(row as u32, 0),
        )
    };
    let mut paged = CommitStore::default();
    paged.append_records(&records[..9]);
    assert_eq!(plan(&paged), [0, 1, 2, 3, 4, 5, 6, 7, 8]);
    paged.append_records(&records[9..]);
    let mut whole = CommitStore::default();
    whole.append_records(&records);
    assert_eq!(plan(&paged), plan(&whole));
    assert_eq!(plan(&whole), order(&dag(&FORK)));
}

#[test]
fn random_children_first_dags_stay_a_permutation_with_parents_below() {
    let mut seed = 0x02f6_e2b1_u32;
    let mut rand = move |below: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((u64::from(seed) * u64::from(below)) >> 32) as u32
    };
    for _ in 0..300 {
        let n = 1 + rand(60) as usize;
        let parents: Vec<Vec<i32>> = (0..n)
            .map(|row| {
                let mut links = Vec::new();
                let wanted = if rand(10) == 0 {
                    0
                } else if rand(5) == 0 {
                    2
                } else {
                    1
                };
                for _ in 0..wanted {
                    let target = row + 1 + rand(8) as usize;
                    if target < n && !links.contains(&(target as i32)) {
                        links.push(target as i32);
                    } else if target >= n && rand(2) == 0 && !links.contains(&-1) {
                        links.push(-1);
                    }
                }
                links
            })
            .collect();
        let result = order(&parents);
        let mut sorted = result.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..n as u32).collect::<Vec<_>>());
        let mut position = vec![0; n];
        for (index, &row) in result.iter().enumerate() {
            position[row as usize] = index;
        }
        for (row, links) in parents.iter().enumerate() {
            for &parent in links {
                assert!(parent < 0 || position[parent as usize] > position[row]);
            }
        }
    }
}
