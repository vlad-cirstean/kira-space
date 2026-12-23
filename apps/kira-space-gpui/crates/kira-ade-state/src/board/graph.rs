//! Relations between planner branches, derived once per snapshot.

use std::collections::{HashMap, HashSet};

use kira_wire::adewire::{Board, Branch, Task};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub with: String,
    pub files: Vec<String>,
}

#[derive(Debug, Default)]
pub struct BranchGraph<'a> {
    pub by_branch: HashMap<&'a str, &'a Branch>,
    pub by_task: HashMap<&'a str, &'a Task>,
    /// Stacking parent: `plan.queuedAfter` first, else a base that is itself a planner branch.
    pub parent_of: HashMap<&'a str, &'a str>,
    pub kids: HashMap<&'a str, Vec<&'a str>>,
    pub conflicts: HashMap<&'a str, Vec<Conflict>>,
    /// Branches with a pair whose conflict check still runs.
    pub pair_checking: HashSet<&'a str>,
    /// Branches with a pair whose conflict check failed all retries: status unknown.
    pub pair_failed: HashSet<&'a str>,
    shared: HashMap<(&'a str, &'a str), &'a [String]>,
}

/// A branch not created yet.
pub fn is_draft(branch: &Branch) -> bool {
    branch.name.is_empty()
}

/// `feat/x` becomes `x`: the branch name without its first path segment.
pub fn short_branch_name(name: &str) -> &str {
    name.split_once('/')
        .filter(|(head, _)| !head.is_empty())
        .map_or(name, |(_, rest)| rest)
}

impl<'a> BranchGraph<'a> {
    pub fn new(board: &'a Board) -> Self {
        let mut graph = Self::default();
        for branch in &board.branches {
            graph.by_branch.insert(&branch.id, branch);
        }
        for task in &board.tasks {
            graph.by_task.insert(&task.id, task);
        }
        let plan_branches: Vec<&'a Branch> = board
            .tasks
            .iter()
            .flat_map(|task| &task.branch_ids)
            .filter_map(|id| graph.by_branch.get(id.as_str()).copied())
            .collect();
        for branch in &plan_branches {
            graph.kids.insert(&branch.id, Vec::new());
        }
        for branch in &plan_branches {
            let queued = board.plan.queued_after.get(&branch.id);
            let parent = match queued.filter(|p| !p.is_empty()) {
                Some(parent) => parent.as_str(),
                None if graph.by_branch.contains_key(branch.base_branch_id.as_str()) => {
                    &branch.base_branch_id
                }
                None => continue,
            };
            graph.parent_of.insert(&branch.id, parent);
            if let Some(kids) = graph.kids.get_mut(parent) {
                kids.push(&branch.id);
            }
        }
        for pair in &board.pairs {
            graph.shared.insert((&pair.a, &pair.b), &pair.shared);
            graph.shared.insert((&pair.b, &pair.a), &pair.shared);
        }
        graph.find_conflicts(board, &plan_branches);
        graph
    }

    fn find_conflicts(&mut self, board: &'a Board, plan_branches: &[&'a Branch]) {
        let mut pairs = HashMap::new();
        for pair in &board.pairs {
            pairs.insert((pair.a.as_str(), pair.b.as_str()), pair);
            pairs.insert((pair.b.as_str(), pair.a.as_str()), pair);
        }
        for branch in plan_branches {
            if branch.kind != "mine" || branch.merged_into_main || is_draft(branch) {
                continue;
            }
            let ancestors = self.ancestors(&branch.id);
            for review in plan_branches {
                if review.kind != "review"
                    || review.code_repo_id != branch.code_repo_id
                    || ancestors.contains(&review.id.as_str())
                {
                    continue;
                }
                let Some(pair) = pairs.get(&(branch.id.as_str(), review.id.as_str())) else {
                    continue;
                };
                if pair.checking {
                    self.pair_checking.extend([branch.id.as_str(), &review.id]);
                }
                if pair.check_failed {
                    self.pair_failed.extend([branch.id.as_str(), &review.id]);
                }
                if pair.conflicts.is_empty() {
                    continue;
                }
                for (of, with) in [(branch, review), (review, branch)] {
                    self.conflicts.entry(&of.id).or_default().push(Conflict {
                        with: with.id.clone(),
                        files: pair.conflicts.clone(),
                    });
                }
            }
        }
    }

    /// Nearest first; a base or queue cycle stops at the first repeat.
    pub fn ancestors(&self, id: &str) -> Vec<&'a str> {
        let mut out: Vec<&'a str> = Vec::new();
        let mut next = self.parent_of.get(id).copied();
        while let Some(parent) = next {
            if parent == id || out.contains(&parent) {
                break;
            }
            out.push(parent);
            next = self.parent_of.get(parent).copied();
        }
        out
    }

    pub fn root_of<'b>(&self, id: &'b str) -> &'b str
    where
        'a: 'b,
    {
        self.ancestors(id).last().copied().unwrap_or(id)
    }

    /// Files both branches change; empty when the pair is unknown.
    pub fn shared(&self, a: &str, b: &str) -> &'a [String] {
        self.shared.get(&(a, b)).copied().unwrap_or_default()
    }
}
