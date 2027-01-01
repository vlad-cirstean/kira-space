//! Git of a host task: the desktop keeps a bare mirror per repository and every credential, the
//! host keeps bare repositories and worktrees, and pack streams join them. Here are the ids, the
//! paths, the refspecs, git's `ext::` addresses, what a routed push may carry and the step lines.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kira_git_porcelain::Args;
use kira_runner_proto::message::{OP_FETCH, OP_PULL, OP_PUSH, RoutedOp};

const MAX_ID_LEN: usize = 128;

/// Pack stream fetches of a seed before the bundle fallback, and the wait between them.
pub const SEED_TRIES: usize = 3;
pub const SEED_RETRY_WAIT: Duration = Duration::from_millis(500);

/// A routed op that ended non-zero: it needs the user. The running and done states are the
/// protocol's `OP_RUNNING` and `OP_OK`.
pub const OP_BLOCKED: &str = "blocked";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdKind {
    Host,
    Repo,
    Task,
    Terminal,
}

impl IdKind {
    fn word(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Repo => "repo",
            Self::Task => "task",
            Self::Terminal => "terminal",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The id itself is not repeated: it is a stranger's text.
    BadId(IdKind),
    /// A path in a host that is not absolute, or holds a blank or `%`.
    BadPath(&'static str),
    BadBranch,
    BadAddress,
    SeedIncomplete,
    UnknownOp,
    PushNeedsBranch,
    /// Nothing says which branches this host owns.
    PushNotAllowed {
        branch: String,
    },
    PushNotOwned {
        branch: String,
    },
    PushDefaultBranch {
        branch: String,
    },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadId(kind) => write!(f, "hostgit: bad {} id", kind.word()),
            Self::BadPath(what) => {
                write!(f, "hostgit: {what} must be an absolute path without spaces")
            }
            Self::BadBranch => f.write_str("hostgit: bad branch"),
            Self::BadAddress => f.write_str("hostgit: a value cannot be part of an ext:: address"),
            Self::SeedIncomplete => f.write_str("hostgit: seed needs source, base and branch"),
            Self::UnknownOp => f.write_str("unknown op"),
            Self::PushNeedsBranch => f.write_str("push needs a branch"),
            Self::PushNotAllowed { branch } => {
                write!(f, "push {branch}: not allowed from this host")
            }
            Self::PushNotOwned { branch } => {
                write!(f, "push {branch}: not a branch of a task in this host")
            }
            Self::PushDefaultBranch { branch } => {
                write!(
                    f,
                    "push {branch}: the default branch is not pushed from a host"
                )
            }
        }
    }
}

impl std::error::Error for Refusal {}

/// Host, repository, task and terminal ids become path elements and address parts:
/// `^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$` without `..`.
pub fn check_id(kind: IdKind, id: &str) -> Result<(), Refusal> {
    let shaped = id.len() <= MAX_ID_LEN
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !id.contains("..");
    if shaped {
        Ok(())
    } else {
        Err(Refusal::BadId(kind))
    }
}

/// A path a routed op or a seed names in a host. `what` says which one.
pub fn check_host_path(what: &'static str, path: &str) -> Result<(), Refusal> {
    if path.starts_with('/') && !path.contains([' ', '\t', '\r', '\n', '%']) {
        Ok(())
    } else {
        Err(Refusal::BadPath(what))
    }
}

/// The part of the branch check that needs no git: a leading `-` would read as an option. Git
/// judges the rest with [`check_branch_args`].
pub fn check_branch(name: &str) -> Result<(), Refusal> {
    if name.is_empty() || name.starts_with('-') {
        Err(Refusal::BadBranch)
    } else {
        Ok(())
    }
}

/// One word of an `ext::` address: git splits it at blanks, reads `% ` as a space of the word and
/// `%%` as a percent sign.
fn ext_word(value: &str) -> Result<String, Refusal> {
    if value.is_empty() || value.contains(['\t', '\r', '\n', '\0']) {
        return Err(Refusal::BadAddress);
    }
    Ok(value.replace('%', "%%").replace(' ', "% "))
}

/// The address the desktop fetches a host repository by: `kira-runner gitbridge` of this machine.
/// `%S` is git's place for the service.
pub fn bridge_url(runner: &str, host_id: &str, host_repo: &str) -> Result<String, Refusal> {
    check_id(IdKind::Host, host_id)?;
    Ok(format!(
        "ext::{} gitbridge {host_id} %S {}",
        ext_word(runner)?,
        ext_word(host_repo)?
    ))
}

/// The address a host fetches a mirror by: its runner's `pack-bridge`.
pub fn pack_bridge_url(runner: &str, repo_id: &str) -> Result<String, Refusal> {
    check_id(IdKind::Repo, repo_id)?;
    Ok(format!(
        "ext::{} pack-bridge %S desktop:{repo_id}",
        ext_word(runner)?
    ))
}

/// The desktop's folder of what it keeps for `host_id`: mirrors and task caches. Removing the
/// host removes it.
pub fn host_dir(kira_home: &Path, host_id: &str) -> Result<PathBuf, Refusal> {
    check_id(IdKind::Host, host_id)?;
    Ok(kira_home.join("hosts").join(host_id))
}

pub fn mirrors_dir(kira_home: &Path, host_id: &str) -> Result<PathBuf, Refusal> {
    Ok(host_dir(kira_home, host_id)?.join("mirrors"))
}

pub fn mirror_path(mirrors_dir: &Path, repo_id: &str) -> Result<PathBuf, Refusal> {
    check_id(IdKind::Repo, repo_id)?;
    Ok(mirrors_dir.join(format!("{repo_id}.git")))
}

/// The local folder of a task folder's offline copy.
pub fn task_copy_dir(kira_home: &Path, host_id: &str, task_id: &str) -> Result<PathBuf, Refusal> {
    check_id(IdKind::Task, task_id)?;
    Ok(host_dir(kira_home, host_id)?
        .join("taskcache")
        .join(task_id))
}

/// The bare repository of `repo_id` under the host's work volume.
pub fn repo_path(work: &str, repo_id: &str) -> Result<String, Refusal> {
    check_id(IdKind::Repo, repo_id)?;
    Ok(format!("{work}/repos/{repo_id}.git"))
}

/// The worktree of a task's branch. A branch with a `..` segment would leave the folder.
pub fn worktree_path(work: &str, repo_id: &str, branch: &str) -> Result<String, Refusal> {
    check_id(IdKind::Repo, repo_id)?;
    check_branch(branch)?;
    if branch
        .split('/')
        .any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(Refusal::BadBranch);
    }
    Ok(format!("{work}/wt/{repo_id}/{branch}"))
}

pub fn task_root(work: &str, task_id: &str) -> Result<String, Refusal> {
    check_id(IdKind::Task, task_id)?;
    Ok(format!("{work}/tasks/{task_id}"))
}

/// Where a seed's bundle lies in the host until it is fetched.
pub fn bundle_path(work: &str, repo_id: &str) -> Result<String, Refusal> {
    check_id(IdKind::Repo, repo_id)?;
    Ok(format!("{work}/tmp/{repo_id}.bundle"))
}

fn head_ref(branch: &str) -> String {
    format!("refs/heads/{branch}")
}

fn remote_ref(branch: &str) -> String {
    format!("refs/remotes/origin/{branch}")
}

/// Makes a branch of the fetching side equal to that of the other.
pub fn branch_refspec(branch: &str) -> String {
    let name = head_ref(branch);
    format!("+{name}:{name}")
}

/// The ref a routed push sends to origin, unforced.
pub fn push_refspec(branch: &str) -> String {
    let name = head_ref(branch);
    format!("{name}:{name}")
}

/// The two refspecs of a pull or fetch: the mirror from origin, then the host from the mirror.
/// `None` is every branch.
pub fn pull_refspecs(branch: Option<&str>) -> (String, String) {
    let (theirs, ours) = match branch {
        Some(branch) => (head_ref(branch), remote_ref(branch)),
        None => (head_ref("*"), remote_ref("*")),
    };
    (format!("+{theirs}:{ours}"), format!("+{ours}:{ours}"))
}

fn words<const N: usize>(list: [&str; N]) -> Args {
    list.map(OsString::from).to_vec()
}

pub fn check_branch_args(name: &str) -> Args {
    words(["check-ref-format", "--branch", name])
}

pub fn init_bare_args(path: &str) -> Args {
    words(["init", "--bare", "-q", path])
}

/// A fetch without tags; a positive `depth` makes it shallow.
pub fn fetch_args(from: &str, refspec: &str, depth: Option<u32>) -> Args {
    let mut out = words(["fetch", "-q", "--no-tags"]);
    if let Some(depth) = depth.filter(|&depth| depth > 0) {
        out.extend(["--depth".into(), depth.to_string().into()]);
    }
    out.extend([from.into(), refspec.into()]);
    out
}

/// [`fetch_args`] from an `ext::` address, which git refuses unless the command allows it.
pub fn fetch_ext_args(url: &str, refspecs: &[&str], depth: Option<u32>) -> Args {
    let mut out = words([
        "-c",
        "protocol.ext.allow=always",
        "fetch",
        "-q",
        "--no-tags",
    ]);
    if let Some(depth) = depth.filter(|&depth| depth > 0) {
        out.extend(["--depth".into(), depth.to_string().into()]);
    }
    out.push(url.into());
    out.extend(refspecs.iter().map(OsString::from));
    out
}

pub fn bundle_create_args(file: &Path, base: &str) -> Args {
    let mut out = words(["bundle", "create", "-q"]);
    out.extend([file.into(), head_ref(base).into()]);
    out
}

/// Fails when the branch does not exist.
pub fn verify_branch_args(branch: &str) -> Args {
    words(["rev-parse", "--verify", "-q", &head_ref(branch)])
}

pub fn tip_args(branch: &str) -> Args {
    words(["rev-parse", &head_ref(branch)])
}

pub fn remote_tip_args(branch: &str) -> Args {
    words(["rev-parse", &remote_ref(branch)])
}

pub fn merge_remote_args(branch: &str) -> Args {
    words(["merge", "--ff-only", &remote_ref(branch)])
}

pub fn origin_url_args() -> Args {
    words(["remote", "get-url", "origin"])
}

pub fn origin_head_args() -> Args {
    words(["symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"])
}

/// The task worktree on its branch; a branch the host has not yet is made from `base`.
pub fn worktree_add_args(worktree: &str, branch: &str, base: &str, branch_exists: bool) -> Args {
    if branch_exists {
        words(["worktree", "add", "-q", worktree, branch])
    } else {
        words(["worktree", "add", "-q", "-b", branch, worktree, base])
    }
}

/// One seed: the base branch from the user's clone into the host, and the task's worktree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seed {
    pub host_id: String,
    pub repo_id: String,
    /// The user's clone on this machine; the mirror takes `base` from it.
    pub source: PathBuf,
    pub base: String,
    /// The task branch; equal to `base` it is the base itself.
    pub branch: String,
    pub work: String,
    /// The runner program in the host.
    pub runner: String,
    /// Commits to seed with; `None` is the whole history.
    pub depth: Option<u32>,
}

impl Seed {
    pub fn check(&self) -> Result<(), Refusal> {
        check_id(IdKind::Host, &self.host_id)?;
        check_id(IdKind::Repo, &self.repo_id)?;
        check_host_path("work root", &self.work)?;
        check_host_path("runner", &self.runner)?;
        if self.base.is_empty() || self.branch.is_empty() || self.source.as_os_str().is_empty() {
            return Err(Refusal::SeedIncomplete);
        }
        check_branch(&self.base)?;
        check_branch(&self.branch)
    }

    /// A branch that is the base is never fetched over an existing worktree: that would reset the
    /// host's own commits on it.
    pub fn keeps_existing_worktree(&self) -> bool {
        self.base == self.branch
    }
}

/// The checks of a routed op before anything of it is used.
pub fn check_op(op: &RoutedOp) -> Result<(), Refusal> {
    check_id(IdKind::Repo, &op.repo)?;
    check_host_path("git dir", &op.git_dir)?;
    check_host_path("worktree", &op.dir)?;
    check_host_path("runner", &op.runner)?;
    if ![OP_PUSH, OP_PULL, OP_FETCH].contains(&op.op.as_str()) {
        return Err(Refusal::UnknownOp);
    }
    if !op.branch.is_empty() {
        check_branch(&op.branch)?;
    }
    Ok(())
}

/// The user's credentials carry only a branch a task in this host owns, and never the default one.
/// `owned` is `None` when nothing can say; `origin_head` is the output of [`origin_head_args`].
pub fn check_push(
    branch: &str,
    owned: Option<bool>,
    origin_head: Option<&str>,
) -> Result<(), Refusal> {
    if branch.is_empty() {
        return Err(Refusal::PushNeedsBranch);
    }
    let branch = branch.to_owned();
    match owned {
        None => return Err(Refusal::PushNotAllowed { branch }),
        Some(false) => return Err(Refusal::PushNotOwned { branch }),
        Some(true) => {}
    }
    let default = origin_head
        .map(str::trim)
        .map(|head| head.strip_prefix("origin/").unwrap_or(head));
    if default == Some(branch.as_str()) {
        return Err(Refusal::PushDefaultBranch { branch });
    }
    Ok(())
}

/// A commit id cut to 12 characters.
pub fn short_sha(sha: &str) -> &str {
    let sha = sha.trim();
    sha.char_indices()
        .nth(12)
        .map_or(sha, |(end, _)| &sha[..end])
}

/// The first line, for a one-line log.
pub fn first_line(text: &str) -> &str {
    text.split('\n').next().unwrap_or_default()
}

/// The lines origin's server printed during a push.
pub fn remote_lines(stderr: &str) -> impl Iterator<Item = &str> {
    stderr.lines().filter(|line| line.starts_with("remote:"))
}

/// A line of a routed op, as the host's `kira-git` prints it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpStep<'a> {
    MirrorFetch { branch: &'a str },
    MirrorAt { branch: &'a str, tip: &'a str },
    Pushed { branch: &'a str, summary: &'a str },
    OriginFetch { refspec: &'a str },
    HostFetch,
    Fetched,
    Pulled { branch: &'a str, tip: &'a str },
}

impl fmt::Display for OpStep<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::MirrorFetch { branch } => write!(f, "mirror fetch: {branch} from the host"),
            Self::MirrorAt { branch, tip } => {
                write!(f, "mirror fetch: {branch} at {}", short_sha(tip))
            }
            Self::Pushed { branch, summary } => {
                write!(f, "push origin {branch}: ok ({summary})")
            }
            Self::OriginFetch { refspec } => {
                write!(f, "origin fetch: {}", refspec.trim_start_matches('+'))
            }
            Self::HostFetch => f.write_str("host fetch: from the mirror over a pack stream"),
            Self::Fetched => f.write_str("fetch origin: ok"),
            Self::Pulled { branch, tip } => {
                write!(f, "pull {branch}: ok (origin at {})", short_sha(tip))
            }
        }
    }
}

/// A line of a seed, so the first run's log shows what ran where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeedStep<'a> {
    MirrorFetch {
        base: &'a str,
        source: &'a Path,
    },
    HostFetch {
        base: &'a str,
        repo: &'a str,
    },
    HostAt {
        base: &'a str,
        tip: &'a str,
    },
    /// `error` is the failure's first line, already masked by the caller.
    PackFailed {
        error: &'a str,
    },
    Bundle {
        tries: usize,
    },
    BundleWrite {
        file: &'a str,
    },
    WorktreeExists {
        worktree: &'a str,
    },
    WorktreeAdded {
        worktree: &'a str,
        branch: &'a str,
    },
}

impl fmt::Display for SeedStep<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("kira-git seed: ")?;
        match *self {
            Self::MirrorFetch { base, source } => {
                write!(f, "mirror: fetch {base} from {}", source.display())
            }
            Self::HostFetch { base, repo } => write!(
                f,
                "host: fetch {base} into {repo} over the mirror's pack stream"
            ),
            Self::HostAt { base, tip } => write!(f, "host: {base} at {}", short_sha(tip)),
            Self::PackFailed { error } => {
                write!(f, "pack stream failed: {}", first_line(error))
            }
            Self::Bundle { tries } => write!(
                f,
                "pack stream failed {tries} times, falling back to git bundle"
            ),
            Self::BundleWrite { file } => write!(f, "host: write bundle {file}"),
            Self::WorktreeExists { worktree } => write!(f, "worktree: {worktree} exists"),
            Self::WorktreeAdded { worktree, branch } => {
                write!(f, "worktree: {worktree} on {branch}")
            }
        }
    }
}
