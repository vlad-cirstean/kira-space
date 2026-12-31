//! The rules of the one dialog that asks an agent: rebase, change base, merge, start and archive.
//! The prompts an agent reads are English, never translated.

use kira_wire::adewire::{BaseChoice, Branch, BranchRisk, RebaseBlocker, RebasePreview, Session};

use crate::activity::{ActivityKind, activity_kind};
use crate::board::graph::BranchGraph;
use crate::board::rebase::{Act, ActKind, stack_ids};
use crate::sessions::{SessionTitle, session_title};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Rebase,
    /// Rebase onto a review branch and queue after it.
    Queue,
    ChangeBase {
        /// The branch is not created yet, so only the stored base changes.
        draft: bool,
    },
    Merge {
        target: String,
        stale: bool,
    },
    Start,
    Archive,
}

impl Kind {
    pub fn is_rebase(&self) -> bool {
        matches!(self, Self::Rebase | Self::Queue | Self::ChangeBase { .. })
    }

    /// The `request` `AskOrchestrator` takes.
    pub fn request(&self) -> &'static str {
        match self {
            Self::Queue => "queue",
            Self::ChangeBase { .. } => "changeBase",
            _ => "rebase",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub branch_id: String,
    /// A session id, or [`NEW_SESSION`].
    pub choice: String,
}

pub const NEW_SESSION: &str = "new";

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub kind: Kind,
    /// Empty for an archive.
    pub branch_id: String,
    pub task_id: String,
    pub onto: Option<BaseChoice>,
    pub queue_with: String,
    /// The branches a rebase moves.
    pub stack: Vec<String>,
    /// Archive: only the branches with work at risk.
    pub risk: Vec<BranchRisk>,
    pub targets: Vec<Target>,
}

impl Spec {
    fn new(kind: Kind, branch_id: &str) -> Self {
        Self {
            kind,
            branch_id: branch_id.to_string(),
            task_id: String::new(),
            onto: None,
            queue_with: String::new(),
            stack: Vec::new(),
            risk: Vec::new(),
            targets: Vec::new(),
        }
    }

    pub fn act(act: &Act, graph: &BranchGraph) -> Self {
        let (kind, onto, queue_with) = match &act.kind {
            ActKind::Rebase { onto, .. } => (Kind::Rebase, onto.clone(), String::new()),
            ActKind::Queue { with } => (Kind::Queue, None, with.clone()),
            ActKind::ChangeBase { draft } => {
                (Kind::ChangeBase { draft: *draft }, None, String::new())
            }
        };
        Self {
            onto,
            queue_with,
            stack: stack_ids(graph, &act.branch_id),
            ..Self::new(kind, &act.branch_id)
        }
    }

    pub fn merge(sessions: &[Session], branch_id: &str, target: &str, stale: bool) -> Self {
        let kind = Kind::Merge {
            target: target.to_string(),
            stale,
        };
        Self {
            targets: targets_for(sessions, [branch_id]),
            ..Self::new(kind, branch_id)
        }
    }

    pub fn start(branch_id: &str) -> Self {
        Self::new(Kind::Start, branch_id)
    }

    pub fn archive(sessions: &[Session], task_id: &str, risk: &[BranchRisk]) -> Self {
        let risk: Vec<BranchRisk> = risk.iter().filter(|r| at_risk(r)).cloned().collect();
        Self {
            task_id: task_id.to_string(),
            targets: targets_for(sessions, risk.iter().map(|r| r.branch_id.as_str())),
            risk,
            ..Self::new(Kind::Archive, "")
        }
    }
}

/// Uncommitted files or commits no integration branch holds.
pub fn at_risk(risk: &BranchRisk) -> bool {
    !risk.dirty.is_empty() || risk.unmerged > 0
}

pub fn running_tui<'a>(
    sessions: &'a [Session],
    branch_id: &'a str,
) -> impl Iterator<Item = &'a Session> {
    sessions
        .iter()
        .filter(move |s| s.branch_id == branch_id && s.mode == "tui" && s.state == "running")
}

fn targets_for<'a>(sessions: &[Session], ids: impl IntoIterator<Item = &'a str>) -> Vec<Target> {
    ids.into_iter()
        .map(|id| Target {
            branch_id: id.to_string(),
            choice: running_tui(sessions, id)
                .next()
                .map_or_else(|| NEW_SESSION.to_string(), |s| s.id.clone()),
        })
        .collect()
}

/// A stored choice no longer running falls back to the first running one, else a new session.
pub fn resolved_choice(sessions: &[Session], target: &Target) -> String {
    let mut running = running_tui(sessions, &target.branch_id).peekable();
    let first = running.peek().map(|s| s.id.clone());
    if running.any(|s| s.id == target.choice) {
        return target.choice.clone();
    }
    first.unwrap_or_else(|| NEW_SESSION.to_string())
}

/// A running session of a branch the rebase would move under its feet.
pub struct Busy<'a> {
    pub branch: &'a Branch,
    pub session: SessionTitle<'a>,
    pub kind: ActivityKind,
}

pub fn busy<'a>(spec: &Spec, graph: &BranchGraph<'a>, sessions: &'a [Session]) -> Vec<Busy<'a>> {
    if !spec.kind.is_rebase() || spec.kind == (Kind::ChangeBase { draft: true }) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for id in &spec.stack {
        let Some(branch) = graph.by_branch.get(id.as_str()).copied() else {
            continue;
        };
        let running = sessions
            .iter()
            .filter(|s| s.branch_id == branch.id && s.mode == "tui" && s.state == "running");
        for session in running {
            let kind = activity_kind(session);
            if matches!(kind, ActivityKind::Working | ActivityKind::Waiting) {
                out.push(Busy {
                    branch,
                    session: session_title(session, sessions),
                    kind,
                });
            }
        }
    }
    out
}

/// What the person has typed and switched on.
pub struct Answers<'a> {
    /// The message as it would be sent.
    pub message: &'a str,
    pub autostash: bool,
    /// Change base: a base was picked.
    pub picked: bool,
}

/// The blockers that apply: none while only a stored base changes.
pub fn blockers<'a>(kind: &Kind, preview: Option<&'a RebasePreview>) -> &'a [RebaseBlocker] {
    match preview {
        Some(preview) if kind.is_rebase() && *kind != (Kind::ChangeBase { draft: true }) => {
            &preview.blockers
        }
        _ => &[],
    }
}

/// Nothing to rebase, so only the base is saved.
pub fn no_op(kind: &Kind, preview: Option<&RebasePreview>) -> bool {
    kind.is_rebase()
        && *kind != (Kind::ChangeBase { draft: true })
        && preview.is_some_and(|p| p.no_op)
}

pub fn send_disabled(kind: &Kind, preview: Option<&RebasePreview>, answers: &Answers) -> bool {
    let blank = answers.message.trim().is_empty();
    if !kind.is_rebase() {
        return blank;
    }
    if *kind == (Kind::ChangeBase { draft: true }) {
        return !answers.picked;
    }
    let Some(preview) = preview else {
        return true;
    };
    let dirty = preview.blockers.iter().any(|b| b.kind == "dirty");
    preview.blockers.iter().any(|b| b.kind != "dirty")
        || (dirty && !answers.autostash)
        || (!preview.no_op && blank)
}

/// How a prompt names a repo.
pub struct RepoFacts {
    pub nick: String,
    pub name: String,
    pub root: String,
}

pub struct Prompts<'a> {
    pub graph: &'a BranchGraph<'a>,
    pub worktree_base_path: &'a str,
    pub repo: &'a dyn Fn(&str) -> RepoFacts,
}

impl Prompts<'_> {
    /// The branch's worktree, else where the server would create it.
    fn worktree_of(&self, branch: &Branch) -> String {
        if !branch.worktree.is_empty() {
            return branch.worktree.clone();
        }
        let last = branch.name.rsplit('/').find(|s| !s.is_empty());
        format!(
            "{}/{}/{}",
            self.worktree_base_path.trim_end_matches('/'),
            (self.repo)(&branch.code_repo_id).name.replace('/', "-"),
            last.unwrap_or(&branch.name),
        )
    }

    pub fn archive(&self, title: &str, risk: &[BranchRisk]) -> String {
        let mut out =
            format!("Task \"{title}\" is being archived and its worktrees will be deleted.\n");
        for r in risk {
            let Some(branch) = self.graph.by_branch.get(r.branch_id.as_str()) else {
                continue;
            };
            let worktree = if r.worktree.is_empty() {
                self.worktree_of(branch)
            } else {
                r.worktree.clone()
            };
            let nick = (self.repo)(&branch.code_repo_id).nick;
            out.extend(["- ", &nick, " · ", &branch.name, " · ", &worktree]);
            if !r.dirty.is_empty() {
                let paths: Vec<&str> = r.dirty.iter().map(|d| d.path.as_str()).collect();
                out.extend([" · uncommitted: ", &paths.join(", ")]);
            }
            if r.unmerged > 0 {
                out.extend([" · commits not merged into main: ", &r.unmerged.to_string()]);
            }
            out.push('\n');
        }
        out.push_str("Before they are deleted: ");
        out
    }

    /// `note` is the space's own instruction, empty when it has none.
    pub fn start(&self, branch_id: &str, title: &str, note: &str) -> String {
        let Some(branch) = self.graph.by_branch.get(branch_id) else {
            return String::new();
        };
        let jira = self
            .graph
            .by_task
            .get(branch.task_id.as_str())
            .and_then(|t| t.jira.as_ref());
        let repo = (self.repo)(&branch.code_repo_id);
        let mut lines = vec![format!("Task: {title}")];
        if let Some(jira) = jira {
            lines.push(format!("- Jira: {} {}", jira.key, jira.url));
        }
        lines.push(if branch.kind == "mine" && !branch.name.is_empty() {
            format!(
                "- Repo: {} · Branch: {} · Worktree: {}",
                repo.nick,
                branch.name,
                self.worktree_of(branch)
            )
        } else {
            format!("- Repo: {} (read only, in {})", repo.nick, repo.root)
        });
        if !note.is_empty() {
            lines.push(note.to_string());
        }
        lines.join("\n")
    }
}
