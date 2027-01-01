//! A repository: what identifies it, and the gate that keeps a write apart from every read.

use std::ffi::OsString;
use std::fmt;
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use kira_base::sync::unpoisoned;
use kira_git_porcelain::path::{clean_nfc, wire_text};
use kira_service::Ctx;
use kira_wire::gitclient::{HeadState, RepoSummary};
use tokio::sync::{Semaphore, SemaphorePermit};

use crate::errors::{RunError, checked};
use crate::run::{Call, Output, Runner, Spec};

const MAX_READS: u32 = 4;
/// The abbreviated commit id shown to people and used in labels.
const SHORT_SHA: usize = 7;

pub fn short_sha(sha: &str) -> &str {
    sha.get(..SHORT_SHA).unwrap_or(sha)
}

/// A wait for the gate was cancelled: nothing ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GateCancelled;

impl fmt::Display for GateCancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("gitclient: cancelled waiting for the repository's write/read gate")
    }
}

impl std::error::Error for GateCancelled {}

/// Up to [`MAX_READS`] reads or one write. The semaphore serves in order, so a waiting write holds
/// new reads back and is not starved.
pub struct Gate {
    slots: Semaphore,
    writing: AtomicBool,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            slots: Semaphore::new(MAX_READS as usize),
            writing: AtomicBool::new(false),
        }
    }
}

/// A place in the gate; dropping it frees it.
pub struct Permit<'a> {
    writing: Option<&'a AtomicBool>,
    _slots: SemaphorePermit<'a>,
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        if let Some(writing) = self.writing {
            writing.store(false, Ordering::SeqCst);
        }
    }
}

impl Gate {
    async fn take(&self, ctx: &Ctx, slots: u32) -> Result<SemaphorePermit<'_>, GateCancelled> {
        tokio::select! {
            // A free gate admits even a cancelled caller, whose work then fails by itself.
            biased;
            permit = self.slots.acquire_many(slots) => permit.map_err(|_| GateCancelled),
            () = ctx.cancelled() => Err(GateCancelled),
        }
    }

    pub async fn read(&self, ctx: &Ctx) -> Result<Permit<'_>, GateCancelled> {
        Ok(Permit {
            writing: None,
            _slots: self.take(ctx, 1).await?,
        })
    }

    pub async fn write(&self, ctx: &Ctx) -> Result<Permit<'_>, GateCancelled> {
        let slots = self.take(ctx, MAX_READS).await?;
        self.writing.store(true, Ordering::SeqCst);
        Ok(Permit {
            writing: Some(&self.writing),
            _slots: slots,
        })
    }

    /// Whether a write is in progress; auto-fetch skips then.
    pub fn writing(&self) -> bool {
        self.writing.load(Ordering::SeqCst)
    }
}

/// What identifies a repository: the summary the window gets, and the paths as bytes, which are
/// what git gets back.
#[derive(Clone, Debug)]
pub struct Identity {
    pub summary: RepoSummary,
    /// None for a bare repository.
    pub root: Option<PathBuf>,
    pub git_dir: PathBuf,
    /// Differs from `git_dir` in a linked worktree.
    pub common_dir: PathBuf,
}

/// An open repository.
pub struct Repo {
    pub identity: Identity,
    gate: Arc<Gate>,
    runner: Arc<dyn Runner>,
    git: RwLock<Arc<Path>>,
}

impl Repo {
    pub fn new(identity: Identity, runner: Arc<dyn Runner>, git: &Path) -> Self {
        Self {
            identity,
            gate: Arc::default(),
            runner,
            git: RwLock::new(git.into()),
        }
    }

    /// The log and `cat-file` readers hold long-lived processes outside the gate.
    pub fn runner(&self) -> Arc<dyn Runner> {
        self.runner.clone()
    }

    pub fn gate(&self) -> Arc<Gate> {
        self.gate.clone()
    }

    pub async fn read(&self, ctx: &Ctx) -> Result<Permit<'_>, GateCancelled> {
        self.gate.read(ctx).await
    }

    pub async fn write(&self, ctx: &Ctx) -> Result<Permit<'_>, GateCancelled> {
        self.gate.write(ctx).await
    }

    /// The git program this repository starts.
    pub fn git(&self) -> Arc<Path> {
        unpoisoned(self.git.read()).clone()
    }

    /// Points later spawns at a changed `git.path` setting.
    pub fn set_git(&self, git: &Path) {
        *unpoisoned(self.git.write()) = git.into();
    }
}

/// Runs git in one folder for the questions that identify it.
struct Ask<'a> {
    call: &'a Call,
    runner: &'a dyn Runner,
    git: &'a Path,
    dir: &'a Path,
}

impl Ask<'_> {
    async fn run(&self, args: &[&str], ok_exits: &[i32]) -> Result<Output, RunError> {
        let spec = Spec {
            dir: Some(self.dir.to_path_buf()),
            args: args.iter().map(OsString::from).collect(),
            read_only: true,
            ok_exits: ok_exits.to_vec(),
            ..Spec::default()
        };
        self.runner.run(self.call, self.git, spec).await
    }

    /// The one trimmed line of `rev-parse`.
    async fn rev_parse(&self, args: &[&str]) -> Result<Vec<u8>, RunError> {
        let argv: Vec<&str> = std::iter::once("rev-parse")
            .chain(args.iter().copied())
            .collect();
        let result = self.run(&argv, &[]).await;
        let output = checked(self.call, &argv, result)?;
        Ok(output.stdout.trim_ascii().to_vec())
    }

    async fn path(&self, args: &[&str]) -> Result<PathBuf, RunError> {
        let line = self.rev_parse(args).await?;
        Ok(OsString::from_vec(clean_nfc(&line).into()).into())
    }

    async fn dirs(&self) -> Result<(PathBuf, PathBuf), RunError> {
        let git_dir = self
            .path(&["--path-format=absolute", "--absolute-git-dir"])
            .await?;
        let common_dir = self
            .path(&["--path-format=absolute", "--git-common-dir"])
            .await?;
        Ok((git_dir, common_dir))
    }

    /// A symbolic ref that resolves is a branch, one that does not is unborn, none is detached.
    async fn head(&self) -> Result<HeadState, RunError> {
        // Not `--short`: it answers "heads/<name>" when a tag shares the branch's name.
        let symbolic = ["symbolic-ref", "-q", "HEAD"];
        let output = self.run(&symbolic, &[1]).await?;
        if output.code == 0 {
            let name = wire_text(output.stdout.trim_ascii());
            let name = name.strip_prefix("refs/heads/").unwrap_or(&name).to_owned();
            let verify = ["rev-parse", "-q", "--verify", "HEAD"];
            let verified = self.run(&verify, &[1]).await?;
            let kind = match verified.code {
                0 => "branch",
                1 => "unborn",
                _ => {
                    checked(self.call, &verify, Ok(verified))?;
                    "unborn"
                }
            };
            return Ok(HeadState {
                kind: kind.to_owned(),
                name,
                ..HeadState::default()
            });
        }
        // Exit 1 without a word is a detached HEAD; anything else is a failure.
        if output.code != 1 {
            checked(self.call, &symbolic, Ok(output))?;
        }
        let sha = self.rev_parse(&["HEAD"]).await?;
        Ok(HeadState {
            kind: "detached".to_owned(),
            sha: wire_text(&sha),
            ..HeadState::default()
        })
    }
}

/// The git dir and common dir of `dir`, composed.
pub async fn worktree_identity(
    call: &Call,
    runner: &dyn Runner,
    git: &Path,
    dir: &Path,
) -> Result<(PathBuf, PathBuf), RunError> {
    Ask {
        call,
        runner,
        git,
        dir,
    }
    .dirs()
    .await
}

/// The branch, unborn branch or detached commit of `dir`.
pub async fn resolve_head(
    call: &Call,
    runner: &dyn Runner,
    git: &Path,
    dir: &Path,
) -> Result<HeadState, RunError> {
    Ask {
        call,
        runner,
        git,
        dir,
    }
    .head()
    .await
}

/// The repository at `path`. Its id is the root, or the git dir of a bare one: opening a root
/// works again, opening a git dir does not.
pub async fn identify(
    call: &Call,
    runner: &dyn Runner,
    git: &Path,
    path: &Path,
) -> Result<Identity, RunError> {
    let ask = Ask {
        call,
        runner,
        git,
        dir: path,
    };
    let is_bare = ask.rev_parse(&["--is-bare-repository"]).await? == b"true";
    let (git_dir, common_dir) = ask.dirs().await?;
    let root = if is_bare {
        None
    } else {
        Some(ask.path(&["--show-toplevel"]).await?)
    };
    let head = ask.head().await?;
    let text = |path: &Path| wire_text(path.as_os_str().as_encoded_bytes());
    let summary = RepoSummary {
        repo_id: text(root.as_deref().unwrap_or(&git_dir)),
        root: root.as_deref().map(text).unwrap_or_default(),
        git_dir: text(&git_dir),
        common_dir: text(&common_dir),
        is_bare,
        // A linked worktree's git dir is `<common dir>/worktrees/<name>`.
        is_linked_worktree: !is_bare && git_dir != common_dir,
        head,
    };
    Ok(Identity {
        summary,
        root,
        git_dir,
        common_dir,
    })
}
