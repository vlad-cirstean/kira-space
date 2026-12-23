//! The status tag of a branch row and the glyph of its pull request.

use std::collections::HashMap;

use kira_wire::adewire::{Branch, ChangeRequest};

use super::graph::BranchGraph;
use super::timeline::After;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Red,
    Amber,
    Blue,
    Grey,
    Green,
    Purple,
}

impl Tone {
    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Amber => "amber",
            Self::Blue => "blue",
            Self::Grey => "grey",
            Self::Green => "green",
            Self::Purple => "purple",
        }
    }
}

/// What the tag says. Branch names are the ones the reader sees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tag {
    WorktreeCreating,
    WorktreeRemoving,
    WorktreeFailed { error: String },
    NotCreated,
    Preparing { since_ms: i64 },
    SetupFailed,
    Merged,
    Parked,
    Review,
    ReviewConflict { with: String, files: Vec<String> },
    RebasePending { from: String, to: String },
    RebaseInProgress,
    BaseMissing { base: String },
    Conflict { with: String, files: Vec<String> },
    RebaseConflicts { base: String, files: Vec<String> },
    PairCheckFailed,
    NotPushed,
    RemoteAhead { count: i64, upstream: String },
    Behind { behind: i64, base: String },
    SharesFiles { branch: String, file: String },
    Waiting { owner: String, branch: String },
    BaseConflict,
    BaseBehind,
    Checking,
    CheckFailed { reason: String },
    Clean,
}

impl Tag {
    /// The kind `data-kind` shows.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::WorktreeCreating | Self::WorktreeRemoving => "worktreeBusy",
            Self::WorktreeFailed { .. } => "worktreeFailed",
            Self::NotCreated => "notCreated",
            Self::Preparing { .. } => "preparing",
            Self::SetupFailed => "setupFailed",
            Self::Merged => "merged",
            Self::Parked => "parked",
            Self::Review => "review",
            Self::ReviewConflict { .. } => "reviewConflict",
            Self::RebasePending { .. } => "rebasePending",
            Self::RebaseInProgress => "rebaseInProgress",
            Self::BaseMissing { .. } => "baseMissing",
            Self::Conflict { .. } => "conflict",
            Self::RebaseConflicts { .. } => "rebaseConflicts",
            Self::PairCheckFailed | Self::CheckFailed { .. } => "checkFailed",
            Self::NotPushed => "notPushed",
            Self::RemoteAhead { .. } => "remoteAhead",
            Self::Behind { .. } => "behind",
            Self::SharesFiles { .. } => "sharesFiles",
            Self::Waiting { .. } => "waiting",
            Self::BaseConflict | Self::BaseBehind => "baseAttention",
            Self::Checking => "checking",
            Self::Clean => "clean",
        }
    }

    pub fn tone(&self) -> Tone {
        match self {
            Self::WorktreeFailed { .. }
            | Self::SetupFailed
            | Self::ReviewConflict { .. }
            | Self::BaseMissing { .. }
            | Self::Conflict { .. }
            | Self::RebaseConflicts { .. } => Tone::Red,
            Self::RebasePending { .. }
            | Self::RebaseInProgress
            | Self::PairCheckFailed
            | Self::NotPushed
            | Self::RemoteAhead { .. }
            | Self::Behind { .. }
            | Self::SharesFiles { .. }
            | Self::BaseConflict
            | Self::BaseBehind
            | Self::CheckFailed { .. } => Tone::Amber,
            Self::WorktreeCreating
            | Self::WorktreeRemoving
            | Self::Preparing { .. }
            | Self::Review
            | Self::Waiting { .. } => Tone::Blue,
            Self::NotCreated | Self::Parked | Self::Checking => Tone::Grey,
            Self::Clean => Tone::Green,
            Self::Merged => Tone::Purple,
        }
    }
}

pub struct TagInput<'a> {
    pub branch: &'a Branch,
    pub graph: &'a BranchGraph<'a>,
    /// `plan.unpushed` of this branch.
    pub unpushed: bool,
    pub after: &'a HashMap<String, After>,
    /// Short name of the repo's main branch, empty when unresolved.
    pub main_name: &'a str,
}

impl TagInput<'_> {
    fn name_of(&self, id: &str) -> String {
        let branch = self.graph.by_branch.get(id);
        branch.map_or_else(|| id.to_string(), |b| b.name.clone())
    }

    fn base_label(&self) -> String {
        let b = self.branch;
        if b.base_branch_id.is_empty() && (b.base.is_empty() || b.base == self.main_name) {
            "main".to_string()
        } else {
            b.base.clone()
        }
    }

    fn root_is_main(&self) -> bool {
        let parent = self.graph.parent_of.get(self.branch.id.as_str());
        parent.is_none_or(|p| self.graph.by_branch.get(p).is_none_or(|b| b.kind != "mine"))
    }

    fn own_setup(&self) -> Option<Tag> {
        let b = self.branch;
        if !b.worktree_op.is_empty() {
            return Some(if b.worktree_op == "creating" {
                Tag::WorktreeCreating
            } else {
                Tag::WorktreeRemoving
            });
        }
        if !b.worktree_error.is_empty() {
            return Some(Tag::WorktreeFailed {
                error: b.worktree_error.clone(),
            });
        }
        if b.name.is_empty() {
            return Some(Tag::NotCreated);
        }
        match b.setup.as_ref().map(|s| (s.state.as_str(), s.started_at)) {
            Some(("running", since_ms)) => Some(Tag::Preparing { since_ms }),
            Some(("failed", _)) => Some(Tag::SetupFailed),
            _ => None,
        }
    }

    fn standing(&self) -> Option<Tag> {
        let b = self.branch;
        if b.merged_into_main {
            return Some(Tag::Merged);
        }
        if b.kind == "parked" {
            return Some(Tag::Parked);
        }
        if b.kind != "review" {
            return None;
        }
        let conflict = self.conflict();
        Some(
            conflict.map_or(Tag::Review, |(with, files)| Tag::ReviewConflict {
                with,
                files,
            }),
        )
    }

    fn conflict(&self) -> Option<(String, Vec<String>)> {
        let conflict = self.graph.conflicts.get(self.branch.id.as_str())?.first()?;
        Some((self.name_of(&conflict.with), conflict.files.to_vec()))
    }

    fn base_state(&self) -> Option<Tag> {
        let b = self.branch;
        let mine = b.kind == "mine";
        if mine && !b.base_pending_from.is_empty() {
            return Some(Tag::RebasePending {
                from: b.base_pending_from.clone(),
                to: b.base.clone(),
            });
        }
        if mine && b.rebase_in_progress {
            return Some(Tag::RebaseInProgress);
        }
        if mine && b.base_missing {
            return Some(Tag::BaseMissing {
                base: b.base.clone(),
            });
        }
        if let Some((with, files)) = self.conflict() {
            return Some(Tag::Conflict { with, files });
        }
        if b.conflict_check == "done" && !b.conflicts_if_rebased.is_empty() {
            return Some(Tag::RebaseConflicts {
                base: self.base_label(),
                files: b.conflicts_if_rebased.clone(),
            });
        }
        None
    }

    fn drift(&self) -> Option<Tag> {
        let b = self.branch;
        if self.graph.pair_failed.contains(b.id.as_str()) {
            return Some(Tag::PairCheckFailed);
        }
        if self.unpushed {
            return Some(Tag::NotPushed);
        }
        if b.upstream_behind > 0 {
            return Some(Tag::RemoteAhead {
                count: b.upstream_behind,
                upstream: upstream_name(b),
            });
        }
        if self.root_is_main() && b.behind > 0 {
            return Some(Tag::Behind {
                behind: b.behind,
                base: self.base_label(),
            });
        }
        let after = self.after.get(&b.id)?;
        Some(Tag::SharesFiles {
            branch: self.name_of(&after.id),
            file: after.file.clone(),
        })
    }

    fn waiting(&self) -> Option<Tag> {
        let graph = self.graph;
        let parent = graph.parent_of.get(self.branch.id.as_str());
        let review = parent
            .and_then(|p| graph.by_branch.get(p))
            .filter(|p| p.kind == "review");
        if let Some(parent) = review {
            return Some(Tag::Waiting {
                owner: parent.owner.clone(),
                branch: parent.name.clone(),
            });
        }
        let ancestors: Vec<_> = graph
            .ancestors(&self.branch.id)
            .into_iter()
            .filter_map(|id| graph.by_branch.get(id))
            .collect();
        let conflicted = ancestors.iter().any(|a| {
            graph
                .conflicts
                .get(a.id.as_str())
                .is_some_and(|c| !c.is_empty())
                || (a.conflict_check == "done" && !a.conflicts_if_rebased.is_empty())
        });
        if conflicted {
            return Some(Tag::BaseConflict);
        }
        ancestors
            .iter()
            .any(|a| a.behind > 0)
            .then_some(Tag::BaseBehind)
    }

    fn check(&self) -> Option<Tag> {
        let b = self.branch;
        if b.conflict_check == "checking" || self.graph.pair_checking.contains(b.id.as_str()) {
            return Some(Tag::Checking);
        }
        (b.conflict_check == "failed").then(|| Tag::CheckFailed {
            reason: b.conflict_check_reason.clone(),
        })
    }
}

/// The first rule that applies wins; `Clean` is the last one.
pub fn branch_tag(input: &TagInput) -> Tag {
    input
        .own_setup()
        .or_else(|| input.standing())
        .or_else(|| input.base_state())
        .or_else(|| input.drift())
        .or_else(|| input.waiting())
        .or_else(|| input.check())
        .unwrap_or(Tag::Clean)
}

/// The tracked remote branch as `origin/feat-x`; the inventory reports a full ref.
pub fn upstream_name(branch: &Branch) -> String {
    let full = branch.upstream.as_str();
    full.strip_prefix("refs/remotes/")
        .unwrap_or(full)
        .to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckDot {
    Ok,
    Error,
    Warn,
}

/// What the glyph of a pull request shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrLook {
    pub icon: &'static str,
    pub tone: Tone,
    pub state: String,
    /// The check rollup of an open or draft request, and its corner dot.
    pub checks: Option<(String, CheckDot)>,
    pub review: Option<&'static str>,
    pub mergeable: Option<&'static str>,
    pub auto_merge: bool,
    /// The host's totals; `None` when it does not say, or says zero.
    pub comments: Option<i64>,
    pub reviews: Option<i64>,
}

/// Shape is the state; the tone is the first of conflicts, changes requested, auto-merge and
/// approval, else the state's.
pub fn pr_look(request: &ChangeRequest) -> PrLook {
    let (icon, base) = match request.state.as_str() {
        "draft" => ("git-pull-request-draft", Tone::Grey),
        "merged" => ("git-merge", Tone::Purple),
        "closed" => ("git-pull-request-closed", Tone::Grey),
        _ => ("git-pull-request", Tone::Blue),
    };
    let live = matches!(request.state.as_str(), "open" | "draft");
    let mut look = PrLook {
        icon,
        tone: base,
        state: request.state.clone(),
        checks: None,
        review: None,
        mergeable: None,
        auto_merge: false,
        comments: request.comments.filter(|n| *n > 0),
        reviews: request.reviews.filter(|n| *n > 0),
    };
    if !live {
        return look;
    }
    let checks = request.checks_state.to_lowercase();
    let dot = match checks.as_str() {
        "success" => Some(CheckDot::Ok),
        "failure" | "error" => Some(CheckDot::Error),
        "pending" | "expected" => Some(CheckDot::Warn),
        _ => None,
    };
    look.checks = dot.map(|dot| (checks, dot));
    look.review = match request.review_decision.as_str() {
        "APPROVED" => Some("approved"),
        "CHANGES_REQUESTED" => Some("changesRequested"),
        "REVIEW_REQUIRED" => Some("reviewRequired"),
        _ => None,
    };
    look.mergeable = match request.mergeable.as_str() {
        "mergeable" => Some("mergeable"),
        "conflicting" => Some("conflicting"),
        _ => None,
    };
    look.auto_merge = request.auto_merge;
    look.tone = if look.mergeable == Some("conflicting") {
        Tone::Red
    } else if look.review == Some("changesRequested") {
        Tone::Amber
    } else if look.auto_merge {
        Tone::Purple
    } else if look.review == Some("approved") {
        Tone::Green
    } else {
        base
    };
    look
}

/// One integration target or environment a branch of one's own is on: `dev ✓`, `▲prod ⚠`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chip {
    pub label: String,
    pub stale: bool,
    pub kind: ChipKind,
    /// The integration target or the environment.
    pub subject: String,
    /// The backend's note or error, else the deployed sha.
    pub detail: String,
    pub sha: String,
}

/// What a chip says, for the sentence behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipKind {
    Merged,
    MergeStale,
    Deployed,
    DeployUnknown,
    DeployStale,
}

fn chips_apply(branch: &Branch) -> bool {
    branch.kind == "mine" && !branch.name.is_empty()
}

/// Nothing for a target the branch is not merged into.
pub fn integration_chips(branch: &Branch) -> Vec<Chip> {
    if !chips_apply(branch) {
        return Vec::new();
    }
    let merged = branch
        .integration
        .iter()
        .filter(|i| i.status != "not merged");
    merged
        .map(|i| {
            let target = match i.target.as_str() {
                "develop" => "dev",
                "staging" => "stg",
                "release" => "rel",
                other => other,
            };
            let stale = i.status != "merged";
            Chip {
                label: format!("{target} {}", if stale { '⚠' } else { '✓' }),
                stale,
                kind: if stale {
                    ChipKind::MergeStale
                } else {
                    ChipKind::Merged
                },
                subject: i.target.clone(),
                detail: i.note.clone(),
                sha: String::new(),
            }
        })
        .collect()
}

/// Nothing for an environment the branch is not deployed to.
pub fn deployment_chips(branch: &Branch) -> Vec<Chip> {
    if !chips_apply(branch) {
        return Vec::new();
    }
    let deployed = branch
        .deployments
        .iter()
        .filter(|d| d.status != "not deployed");
    deployed
        .map(|d| {
            let (mark, stale, kind, detail) = match d.status.as_str() {
                "deployed" => ('✓', false, ChipKind::Deployed, &d.deployed_sha),
                "unknown" => ('?', false, ChipKind::DeployUnknown, &d.error),
                _ => ('⚠', true, ChipKind::DeployStale, &d.note),
            };
            Chip {
                label: format!("▲{} {mark}", d.env),
                stale,
                kind,
                subject: d.env.clone(),
                detail: detail.clone(),
                sha: d.deployed_sha.clone(),
            }
        })
        .collect()
}
