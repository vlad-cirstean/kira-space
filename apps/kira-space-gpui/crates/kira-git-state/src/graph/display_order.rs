//! A local topological order that keeps a branch's first-parent chain together under its fork.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// `parents(row)` gives the parent rows, `-1` for one not loaded; `first_parent_sha` names an
/// unloaded first parent, so chains forking off the same commit stay together.
pub fn local_topo_order<'a>(
    rows: usize,
    parents: impl Fn(usize) -> &'a [i32],
    first_parent_sha: impl Fn(usize) -> Option<String>,
) -> Vec<u32> {
    let mut order = Vec::with_capacity(rows);
    let mut child_count = vec![0u32; rows];
    for row in 0..rows {
        for parent in parents(row) {
            if let Ok(parent) = usize::try_from(*parent) {
                child_count[parent] += 1;
            }
        }
    }
    let first = |row: usize| parents(row).first().copied();

    // First-parent chains that no other child joins.
    let mut chain_of = vec![usize::MAX; rows];
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    for row in 0..rows {
        if chain_of[row] != usize::MAX {
            continue;
        }
        let chain = top.len();
        top.push(row);
        let mut last = row;
        chain_of[row] = chain;
        while let Some(parent) = first(last).and_then(|p| usize::try_from(p).ok()) {
            if child_count[parent] != 1 || chain_of[parent] != usize::MAX {
                break;
            }
            chain_of[parent] = chain;
            last = parent;
        }
        bottom.push(last);
    }

    // The commit each chain forks from: a row, or a key past the rows for an unloaded sha.
    let mut sha_keys = HashMap::new();
    let keys: Vec<Option<usize>> = bottom
        .iter()
        .map(|&row| match first(row) {
            Some(parent) if parent >= 0 => Some(parent as usize),
            Some(_) => first_parent_sha(row).map(|sha| {
                let next = rows + sha_keys.len();
                *sha_keys.entry(sha).or_insert(next)
            }),
            None => None,
        })
        .collect();

    let key_count = rows + sha_keys.len();
    let mut key_top: Vec<Option<usize>> = vec![None; key_count];
    let mut below: Vec<Option<usize>> = vec![None; top.len()];
    let mut parked: Vec<Option<usize>> = vec![None; top.len()];
    let mut remaining = child_count.clone();
    let mut ready: BinaryHeap<Reverse<usize>> = (0..rows)
        .filter(|&row| remaining[row] == 0)
        .map(Reverse)
        .collect();
    while let Some(Reverse(row)) = ready.pop() {
        let chain = chain_of[row];
        let key = keys[chain];
        if let Some(key) = key
            && row != top[chain]
            && key_top[key] != Some(chain)
        {
            parked[chain] = Some(row);
            continue;
        }
        order.push(row as u32);
        if let Some(key) = key {
            if row == top[chain] {
                below[chain] = key_top[key];
                key_top[key] = Some(chain);
            }
            if row == bottom[chain] {
                key_top[key] = below[chain];
                if let Some(under) = below[chain]
                    && let Some(waiting) = parked[under].take()
                {
                    ready.push(Reverse(waiting));
                }
            }
        }
        for parent in parents(row) {
            if let Ok(parent) = usize::try_from(*parent) {
                remaining[parent] -= 1;
                if remaining[parent] == 0 {
                    ready.push(Reverse(parent));
                }
            }
        }
    }
    order
}

#[cfg(test)]
#[path = "display_order_tests.rs"]
mod tests;
