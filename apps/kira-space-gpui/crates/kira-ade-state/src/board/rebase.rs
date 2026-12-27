//! The one rule behind every rebase control, and the fixes a branch row's menu offers.

use std::collections::{HashMap, HashSet};

use kira_wire::adewire::{BaseChoice, Branch};

use super::graph::{BranchGraph, is_draft};
use super::tags::Tag;
use super::timeline::After;

/// The base a branch shows: its stacking parent, else its stored base, else main.
pub fn base_name(branch: &Branch, graph: &BranchGraph, main_name: &str) -> String {
    let parent = graph
        .parent_of
        .get(branch.id.as_str())
        .and_then(|p| graph.by_branch.get(p));
    [
        parent.map(|p| p.name.as_str()),
        Some(branch.base.as_str()),
        Some(main_name),
    ]
    .into_iter()
    .flatten()
    .find(|name| !name.is_empty())
    .unwrap_or("main")
    .to_string()
}

/// The branch plus every created branch of mine stacked on it, depth first.
pub fn stack_ids(graph: &BranchGraph, root: &str) -> Vec<String> {
    fn down(graph: &BranchGraph, id: &str, seen: &mut HashSet<String>, out: &mut Vec<String>) {
        for kid in graph.kids.get(id).into_iter().flatten() {
            let mine = graph
                .by_branch
                .get(kid)
                .is_some_and(|b| b.kind == "mine" && !is_draft(b));
            // A base or queue cycle must not recurse forever.
            if mine && seen.insert((*kid).to_string()) {
                out.push((*kid).to_string());
                down(graph, kid, seen, out);
            }
        }
    }
    let mut out = vec![root.to_string()];
    let mut seen = HashSet::from([root.to_string()]);
    down(graph, root, &mut seen, &mut out);
    out
}

/// Why an act does what it says, or why it cannot start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tip {
    BaseMissing { base: String },
    Onto { branch: String, base: String },
    SharesFile { base: String, file: String },
    ConflictWith { base: String, files: Vec<String> },
    ChangeBase { branch: String, base: String },
    ChangeBaseDraft { base: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ActKind {
    Rebase {
        /// `None`: the current base.
        onto: Option<BaseChoice>,
        retry: bool,
    },
    /// Rebase onto a review branch and queue after it.
    Queue { with: String },
    ChangeBase {
        /// The branch is not created yet, so only the stored base changes.
        draft: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Act {
    pub id: &'static str,
    pub kind: ActKind,
    /// The branch it applies to: a stack root for a rebase onto the stack's base.
    pub branch_id: String,
    /// The base the label names.
    pub base: String,
    pub tip: Tip,
    pub disabled: bool,
}

struct Rules<'a> {
    branch: &'a Branch,
    graph: &'a BranchGraph<'a>,
    after: &'a HashMap<String, After>,
    main_name: &'a str,
}

impl Rules<'_> {
    fn name_of(&self, id: &str) -> String {
        self.graph
            .by_branch
            .get(id)
            .map_or_else(String::new, |b| b.name.clone())
    }

    fn base_of(&self, id: &str) -> String {
        self.graph
            .by_branch
            .get(id)
            .map_or_else(String::new, |b| base_name(b, self.graph, self.main_name))
    }

    fn missing_base(&self, id: &str) -> Option<Tip> {
        let b = self.graph.by_branch.get(id)?;
        b.base_missing.then(|| Tip::BaseMissing {
            base: b.base.clone(),
        })
    }

    /// An act enabled unless `why` says otherwise.
    fn act(
        &self,
        id: &'static str,
        kind: ActKind,
        branch_id: &str,
        base: String,
        why: Option<Tip>,
        tip: Tip,
    ) -> Act {
        Act {
            id,
            kind,
            branch_id: branch_id.to_string(),
            base,
            disabled: why.is_some(),
            tip: why.unwrap_or(tip),
        }
    }

    fn rebase_base(&self, root: &str) -> Vec<Act> {
        let b = self.branch;
        let conflicts = b.conflict_check == "done" && !b.conflicts_if_rebased.is_empty();
        let retry = !b.base_pending_from.is_empty();
        let mut targets: Vec<(&str, bool)> = Vec::new();
        if retry {
            targets.push((&b.id, true));
        } else if conflicts && root != b.id {
            targets.push((&b.id, false));
        }
        if let Some(found) = self.graph.by_branch.get(root) {
            let stale = found.behind > 0 || (conflicts && root == b.id);
            if found.kind == "mine" && stale && !(retry && root == b.id) {
                targets.push((&found.id, false));
            }
        }
        targets
            .into_iter()
            .map(|(target, retry)| {
                let id = if retry {
                    "rebase-retry"
                } else if target == b.id && root != b.id {
                    "rebase-self"
                } else {
                    "rebase-base"
                };
                let base = self.base_of(target);
                let tip = Tip::Onto {
                    branch: self.name_of(target),
                    base: base.clone(),
                };
                let kind = ActKind::Rebase { onto: None, retry };
                self.act(id, kind, target, base, self.missing_base(target), tip)
            })
            .collect()
    }

    fn follow(&self) -> Option<Act> {
        let follow = self.after.get(&self.branch.id)?;
        let base = self.name_of(&follow.id);
        if base.is_empty() {
            return None;
        }
        let kind = ActKind::Rebase {
            onto: Some(branch_choice(&follow.id)),
            retry: false,
        };
        let tip = Tip::SharesFile {
            base: base.clone(),
            file: follow.file.clone(),
        };
        Some(self.act("rebase-onto", kind, &self.branch.id, base, None, tip))
    }

    fn queue(&self, root: &str) -> Option<Act> {
        let conflict = self.graph.conflicts.get(self.branch.id.as_str())?.first()?;
        let other = self.graph.by_branch.get(conflict.with.as_str())?;
        let kind = if other.kind == "review" {
            ActKind::Queue {
                with: conflict.with.clone(),
            }
        } else {
            ActKind::Rebase {
                onto: Some(branch_choice(&conflict.with)),
                retry: false,
            }
        };
        let tip = Tip::ConflictWith {
            base: other.name.clone(),
            files: conflict.files.to_vec(),
        };
        Some(self.act("queue", kind, root, other.name.clone(), None, tip))
    }

    fn change_base(&self) -> Act {
        let b = self.branch;
        let draft = is_draft(b);
        let base = base_name(b, self.graph, self.main_name);
        let why = (!draft)
            .then(|| self.missing_base(self.graph.root_of(&b.id)))
            .flatten();
        let tip = if draft {
            Tip::ChangeBaseDraft { base: base.clone() }
        } else {
            Tip::ChangeBase {
                branch: b.name.clone(),
                base: base.clone(),
            }
        };
        let kind = ActKind::ChangeBase { draft };
        self.act("change-base", kind, &b.id, base, why, tip)
    }
}

fn branch_choice(branch_id: &str) -> BaseChoice {
    BaseChoice {
        r#ref: String::new(),
        branch_id: branch_id.to_string(),
    }
}

/// Every rebase act of `branch`, in the order a menu lists them.
pub fn rebase_acts(
    branch: &Branch,
    graph: &BranchGraph,
    after: &HashMap<String, After>,
    main_name: &str,
) -> Vec<Act> {
    if branch.kind != "mine" || branch.merged_into_main {
        return Vec::new();
    }
    let rules = Rules {
        branch,
        graph,
        after,
        main_name,
    };
    if is_draft(branch) {
        return vec![rules.change_base()];
    }
    let root = graph.root_of(&branch.id);
    let mut out = rules.rebase_base(root);
    out.extend(rules.follow());
    out.extend(rules.queue(root));
    out.push(rules.change_base());
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    Merge { target: String, stale: bool },
    Act(Act),
    ForcePush,
}

/// What a right click on a branch row offers; `None` for a branch that is not mine.
pub fn fix_items(
    branch: &Branch,
    graph: &BranchGraph,
    targets: &[String],
    after: &HashMap<String, After>,
    unpushed: bool,
    main_name: &str,
) -> Option<Vec<Fix>> {
    if branch.kind != "mine" {
        return None;
    }
    let draft = is_draft(branch);
    let mut out = Vec::new();
    // A branch not created yet only offers Change base.
    for target in targets.iter().filter(|_| !draft) {
        let status = branch
            .integration
            .iter()
            .find(|i| &i.target == target)
            .map_or("not merged", |i| i.status.as_str());
        if status != "merged" {
            out.push(Fix::Merge {
                target: target.clone(),
                stale: status == "stale",
            });
        }
    }
    let acts = rebase_acts(branch, graph, after, main_name);
    out.extend(acts.into_iter().map(Fix::Act));
    if !draft && unpushed {
        out.push(Fix::ForcePush);
    }
    Some(out)
}

/// A button of a branch row.
#[derive(Clone, Debug, PartialEq)]
pub enum RowAction {
    Act(Act),
    ForcePush,
    Start,
}

/// The buttons a row's tag asks for, then Start for a created branch that never had a session.
pub fn row_actions(tag: &Tag, branch: &Branch, acts: &[Act], had_session: bool) -> Vec<RowAction> {
    let ids: &[&str] = match tag {
        Tag::Conflict { .. } => &["queue"],
        Tag::RebasePending { .. } => &["rebase-retry"],
        Tag::BaseMissing { .. } => &["change-base"],
        Tag::RebaseConflicts { .. } => &["rebase-base", "rebase-self"],
        Tag::Behind { .. } => &["rebase-base"],
        Tag::SharesFiles { .. } => &["rebase-onto"],
        _ => &[],
    };
    let mut out: Vec<RowAction> = acts
        .iter()
        .filter(|a| ids.contains(&a.id))
        .cloned()
        .map(RowAction::Act)
        .collect();
    if *tag == Tag::NotPushed {
        out.push(RowAction::ForcePush);
    }
    let ready = branch.setup.as_ref().is_none_or(|s| s.state == "ready");
    if branch.kind == "mine"
        && !is_draft(branch)
        && !branch.merged_into_main
        && !had_session
        && ready
    {
        out.push(RowAction::Start);
    }
    out
}
