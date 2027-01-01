//! A launch's policy: paths spelled out with links resolved (Seatbelt matches real paths: `/var`
//! is `/private/var`), the git layout of each worktree, and the refusals.

use std::path::{Component, Path};

use kira_base::path::clean;
use kira_files::{FileKind, Kind, Service};
use kira_messages::text::backend::SpaceAdeSandboxPathMissingBody;

use crate::error::SandboxError;
use crate::owner::NetworkMode;
use crate::runtime::Runtime;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    Write,
    Read,
    /// No sandbox.
    #[default]
    Off,
}

impl Access {
    /// The owner's choice; an unknown one is off.
    pub fn of_owner(text: &str) -> Self {
        match text {
            "write" => Self::Write,
            "read" => Self::Read,
            _ => Self::Off,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Read => "read",
            Self::Off => "off",
        }
    }
}

pub const GENERATOR_VERSION: &str = "kira-sbpl/1";

/// A worktree's git directories; `git_dir` equals `common_dir` for a main worktree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitLayout {
    pub worktree: String,
    pub git_dir: String,
    pub common_dir: String,
}

impl GitLayout {
    pub fn linked(&self) -> bool {
        self.git_dir != self.common_dir
    }

    /// Whether `path` is in the common git dir or is a linked worktree's pointer or link file: the
    /// exec redirect refuses writes there.
    pub fn write_protected(&self, path: &str) -> bool {
        if under(path, &self.common_dir) {
            return true;
        }
        self.linked()
            && (path == join(&self.worktree, ".git")
                || pointer_files(&self.git_dir).iter().any(|file| file == path))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    pub run_id: String,
    pub access: Access,
    /// The delegated worktrees (write access); a rebase run lists its whole stack.
    pub write: Vec<String>,
    pub run_dir: String,
    pub read: Vec<String>,
    /// The read worktrees as the caller spelled them, where that differs from `read`.
    pub read_given: Vec<String>,
    pub allow: Vec<String>,
    pub deny_write: Vec<String>,
    pub network: NetworkMode,
    /// The owner's allowlist hosts, set only with the allowlist mode.
    pub hosts: Vec<String>,
    /// Adds the credential read denies, the SSH agent deny and the keychain write deny.
    pub harden: bool,
    pub git: Vec<GitLayout>,
    /// The git common dirs of the writable worktrees; the run writes them whole.
    pub git_common: Vec<String>,
    /// The files through which git picks another config or git dir that already exist; denied
    /// rewrite and create, not unlink, so `git worktree remove` still works. A worktree created
    /// during the run is not listed.
    pub git_protect: Vec<String>,
    /// TMPDIR's parent: `<agent dir>/sandbox/<run id>`.
    pub scratch: String,
    /// The shared build cache, `<agent dir>/sandbox-cache`.
    pub cache: String,
    /// Holds the run's MCP config files; only those files are readable, not the folder.
    pub config_dir: String,
    /// Holds the run's agent context file; readable, never an added folder.
    pub context_dir: String,
    /// Single files the run reads.
    pub read_files: Vec<String>,
    /// The loopback ports the run reaches: the agent server, the allowlist proxy.
    pub ports: Vec<u16>,
}

impl Policy {
    /// Whether the profile leaves the network open.
    pub fn network_on(&self) -> bool {
        self.network == NetworkMode::On
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PolicyInput {
    pub run_id: String,
    pub access: Access,
    /// The delegated worktrees: written with write access, read with read access.
    pub worktrees: Vec<String>,
    /// Always read only (a smart step reads the task worktree while it writes its own folder).
    pub read_worktrees: Vec<String>,
    /// Repo roots outside `worktrees` whose git common dirs the run writes; one that is gone or
    /// not a repo is skipped.
    pub git_roots: Vec<String>,
    /// The working folder; `None` is the first worktree.
    pub run_dir: Option<String>,
    pub read: Vec<String>,
    pub allow: Vec<String>,
    /// Files (they need not exist yet) the profile denies writes to, after every allow.
    pub deny_write: Vec<String>,
    pub network: NetworkMode,
    pub hosts: Vec<String>,
    pub harden: bool,
    pub scratch: String,
    pub cache: String,
    pub config_dir: Option<String>,
    pub context_dir: Option<String>,
    /// Launch files outside `config_dir`'s run names; each is one literal read allow.
    pub read_files: Vec<String>,
    pub ports: Vec<u16>,
}

/// `path` with `~` spelled out, made clean; a relative path is refused.
pub fn expand_home(path: &str, home: &str) -> Result<String, SandboxError> {
    if path == "~" {
        Ok(home.to_owned())
    } else if let Some(rest) = path.strip_prefix("~/") {
        Ok(join(home, rest))
    } else if path.starts_with('/') {
        Ok(clean_text(path))
    } else {
        Err(SandboxError::NotAbsolute(path.to_owned()))
    }
}

/// Builds the policy and creates the scratch and cache folders. The second value lists the notes
/// for paths that are not there.
pub fn resolve(
    input: &PolicyInput,
    runtime: &Runtime,
) -> Result<(Policy, Vec<String>), SandboxError> {
    if input.access == Access::Off {
        return Err(SandboxError::NoAccess);
    }
    if input.worktrees.is_empty() {
        return Err(SandboxError::NoWorktree);
    }
    let home = runtime.home.as_str();
    let mut policy = Policy {
        run_id: input.run_id.clone(),
        access: input.access,
        network: input.network,
        hosts: input.hosts.clone(),
        harden: input.harden,
        ports: input.ports.clone(),
        ..Policy::default()
    };
    let worktrees = real_all(&input.worktrees, home)?;
    let read_only = real_all(&input.read_worktrees, home)?;
    if input.access == Access::Write {
        policy.write.clone_from(&worktrees);
    } else {
        append_unique(&mut policy.read, &worktrees);
    }
    append_unique(&mut policy.read, &read_only);
    policy.read_given = read_given(input, home, &policy.read);
    policy.run_dir.clone_from(&worktrees[0]);
    if let Some(dir) = &input.run_dir {
        policy.run_dir = match real(dir, home)? {
            Ok(path) => path,
            Err(source) => {
                return Err(SandboxError::RunDir {
                    path: dir.clone(),
                    source,
                });
            }
        };
    }
    let guard = Guard::new(runtime)?;
    let mut notes = Vec::new();
    let read_extra = extra_paths(&input.read, home, &guard, &mut notes)?;
    let allow_extra = extra_paths(&input.allow, home, &guard, &mut notes)?;
    append_unique(&mut policy.read, &read_extra);
    if let Some(dir) = &input.config_dir {
        policy.config_dir = real_or_given(&clean_text(dir))?;
    }
    if let Some(dir) = &input.context_dir {
        policy.context_dir = real_or_given(&clean_text(dir))?;
    }
    policy.allow = allow_extra;
    policy.deny_write = resolve_deny_write(&input.deny_write, home)?;
    for file in &input.read_files {
        match real(file, home) {
            Ok(Ok(path)) => append_unique(&mut policy.read_files, &[path]),
            _ => notes.push(missing(file)),
        }
    }
    policy.scratch = ensure_dir(&input.scratch, "tmp")?;
    policy.cache = ensure_dir(&input.cache, "")?;
    let probed: Vec<String> = worktrees.iter().chain(&read_only).cloned().collect();
    for worktree in &probed {
        if let Some(layout) = probe_git(worktree)? {
            policy.git.push(layout);
        }
    }
    for layout in &policy.git {
        if policy.write.contains(&layout.worktree) {
            append_unique(
                &mut policy.git_common,
                std::slice::from_ref(&layout.common_dir),
            );
        }
    }
    for root in &input.git_roots {
        let Ok(Ok(path)) = real(root, home) else {
            continue;
        };
        let Ok(Some(layout)) = probe_git(&path) else {
            continue;
        };
        append_unique(
            &mut policy.git_common,
            std::slice::from_ref(&layout.common_dir),
        );
        if !policy
            .git
            .iter()
            .any(|known| known.worktree == layout.worktree)
        {
            policy.git.push(layout);
        }
    }
    policy.git_protect = git_protected(&policy.git, &policy.git_common)?;
    Ok((policy, notes))
}

fn missing(path: &str) -> String {
    SpaceAdeSandboxPathMissingBody { path: &path }.to_string()
}

/// The files inside a git dir through which git picks another git dir or config.
const GIT_POINTER_NAMES: [&str; 3] = ["gitdir", "commondir", "config.worktree"];

fn pointer_files(dir: &str) -> [String; 3] {
    GIT_POINTER_NAMES.map(|name| join(dir, name))
}

/// The existing pointer files: the common dirs', each linked worktree entry's under them (other
/// tasks' included) and each probed linked worktree's own `.git` file.
fn git_protected(layouts: &[GitLayout], commons: &[String]) -> Result<Vec<String>, SandboxError> {
    let mut out = Vec::new();
    for common in commons {
        out.extend(pointer_files(common));
        let entries = join(common, "worktrees");
        // A common dir without linked worktrees has no such folder.
        for entry in Service::host()
            .read_dir(Path::new(&entries))
            .unwrap_or_default()
        {
            let name = text(Path::new(&entry.name))?;
            out.extend(pointer_files(&join(&entries, &name)));
        }
    }
    for layout in layouts.iter().filter(|layout| layout.linked()) {
        out.push(join(&layout.worktree, ".git"));
    }
    Ok(dedupe(&out))
}

/// The paths no read or allow entry may cover: the keychain folder, and the agent's config
/// folders, whose hooks run unconfined.
struct Guard {
    keychain: Vec<String>,
    config: Vec<String>,
}

impl Guard {
    fn new(runtime: &Runtime) -> Result<Self, SandboxError> {
        let mut guard = Self {
            keychain: Vec::new(),
            config: Vec::new(),
        };
        if runtime.home.is_empty() {
            return Ok(guard);
        }
        let keychains = join(&runtime.home, "Library/Keychains");
        for name in Service::spellings(Path::new(&keychains)) {
            guard.keychain.push(text(&name)?);
        }
        for dir in &runtime.agent.config_dirs {
            for name in Service::spellings(dir) {
                guard.config.push(text(&name)?);
            }
        }
        Ok(guard)
    }

    fn covers(&self, path: &str) -> bool {
        self.keychain
            .iter()
            .any(|held| under(path, held) || under(held, path))
            || self.config.iter().any(|held| under(held, path))
    }
}

/// User paths with links resolved: a missing one is a note, one that covers a guarded path an
/// error.
fn extra_paths(
    list: &[String],
    home: &str,
    guard: &Guard,
    notes: &mut Vec<String>,
) -> Result<Vec<String>, SandboxError> {
    let mut out = Vec::new();
    for entry in list {
        let Ok(Ok(path)) = real(entry, home) else {
            notes.push(missing(entry));
            continue;
        };
        if guard.covers(&path) {
            return Err(SandboxError::Forbidden(entry.clone()));
        }
        append_unique(&mut out, &[path]);
    }
    Ok(out)
}

/// The read worktrees' own spellings that `resolved` does not hold.
fn read_given(input: &PolicyInput, home: &str, resolved: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let delegated: &[String] = if input.access == Access::Read {
        &input.worktrees
    } else {
        &[]
    };
    for worktree in delegated.iter().chain(&input.read_worktrees) {
        if let Ok(path) = expand_home(worktree, home)
            && !resolved.contains(&path)
        {
            append_unique(&mut out, &[path]);
        }
    }
    out
}

/// `path` with `~` spelled out and links resolved; the inner error says it is not there.
fn real(path: &str, home: &str) -> Result<Result<String, kira_files::FileError>, SandboxError> {
    let path = expand_home(path, home)?;
    resolve_links(&path)
}

fn resolve_links(path: &str) -> Result<Result<String, kira_files::FileError>, SandboxError> {
    match Service::host().resolve(Path::new(path)) {
        Ok(real) => Ok(Ok(text(&real)?)),
        Err(error) => Ok(Err(error)),
    }
}

fn real_or_given(path: &str) -> Result<String, SandboxError> {
    Ok(resolve_links(path)?.unwrap_or_else(|_| path.to_owned()))
}

/// Worktree paths with links resolved, each once.
fn real_all(list: &[String], home: &str) -> Result<Vec<String>, SandboxError> {
    let mut out = Vec::new();
    for worktree in list {
        let path = real(worktree, home)?.map_err(|source| SandboxError::Worktree {
            path: worktree.clone(),
            source,
        })?;
        append_unique(&mut out, &[path]);
    }
    Ok(out)
}

/// Each file's folder with links resolved; the file itself may not exist yet.
fn resolve_deny_write(files: &[String], home: &str) -> Result<Vec<String>, SandboxError> {
    let mut out = Vec::new();
    for file in files {
        let path = expand_home(file, home)?;
        let (dir, name) = match path.rsplit_once('/') {
            Some(("", name)) => ("/", name),
            Some(split) => split,
            None => return Err(SandboxError::NotAbsolute(file.clone())),
        };
        let dir = resolve_links(dir)?.map_err(|source| SandboxError::DenyWrite {
            path: file.clone(),
            source,
        })?;
        append_unique(&mut out, &[join(&dir, name)]);
    }
    Ok(out)
}

fn ensure_dir(dir: &str, sub: &str) -> Result<String, SandboxError> {
    if dir.is_empty() {
        return Err(SandboxError::NoDirs);
    }
    let made = join(dir, sub);
    Service::host_private().mkdir_all(Path::new(&made))?;
    Ok(resolve_links(&clean_text(dir))??)
}

/// A worktree's `.git`: a file points at the linked git dir, a folder marks a main worktree;
/// `None` for no checkout.
pub fn probe_git(worktree: &str) -> Result<Option<GitLayout>, SandboxError> {
    let dot_git = join(worktree, ".git");
    let files = Service::host();
    let info = match files.lstat(Path::new(&dot_git)) {
        Ok(info) => info,
        Err(error) if error.kind() == Kind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if info.kind == FileKind::Dir {
        let git_dir = resolve_links(&dot_git)??;
        return Ok(Some(GitLayout {
            worktree: worktree.to_owned(),
            git_dir: git_dir.clone(),
            common_dir: git_dir,
        }));
    }
    let raw = read_text(&dot_git)?;
    let line = raw.trim().split('\n').next().unwrap_or_default();
    let target = line
        .strip_prefix("gitdir:")
        .ok_or_else(|| SandboxError::GitPointer(dot_git.clone()))?
        .trim();
    let git_dir = resolve_links(&pointed(worktree, target, &dot_git)?)??;
    let mut common_dir = git_dir.clone();
    // A git dir without `commondir` is its own common dir.
    if let Ok(link) = read_text(&join(&git_dir, "commondir")) {
        common_dir = resolve_links(&pointed(&git_dir, link.trim(), &dot_git)?)??;
    }
    Ok(Some(GitLayout {
        worktree: worktree.to_owned(),
        git_dir,
        common_dir,
    }))
}

fn read_text(path: &str) -> Result<String, SandboxError> {
    let (bytes, _) = Service::host().read(Path::new(path), 0)?;
    String::from_utf8(bytes).map_err(|_| SandboxError::NotText(path.to_owned()))
}

/// Where a pointer file leads from `base`. An absolute target with `..` is refused: cleaning it
/// as text could name another folder than the file system does, and git writes none.
fn pointed(base: &str, target: &str, dot_git: &str) -> Result<String, SandboxError> {
    if !target.starts_with('/') {
        return Ok(join(base, target));
    }
    if Path::new(target)
        .components()
        .any(|part| part == Component::ParentDir)
    {
        return Err(SandboxError::GitPointer(dot_git.to_owned()));
    }
    Ok(target.to_owned())
}

pub(crate) fn text(path: &Path) -> Result<String, SandboxError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| SandboxError::NotText(path.to_string_lossy().into_owned()))
}

/// `path` without `.`, `..` and doubled slashes.
pub(crate) fn clean_text(path: &str) -> String {
    let bytes = clean(path.as_bytes());
    // Cleaning text that is text only drops whole segments.
    String::from_utf8(bytes).unwrap_or_else(|_| path.to_owned())
}

/// `base` and `rest` as one clean path; an empty `rest` is `base`.
pub(crate) fn join(base: &str, rest: &str) -> String {
    clean_text(&format!("{base}/{rest}"))
}

/// Whether `path` is `root` or lies inside it.
pub(crate) fn under(path: &str, root: &str) -> bool {
    // The one root whose own text ends in the slash.
    if root == "/" {
        return path.starts_with('/');
    }
    path.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub(crate) fn append_unique(list: &mut Vec<String>, add: &[String]) {
    for entry in add {
        if !list.contains(entry) {
            list.push(entry.clone());
        }
    }
}

pub(crate) fn dedupe(list: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    append_unique(&mut out, list);
    out
}

#[cfg(test)]
mod tests {
    use super::under;

    #[test]
    fn everything_lies_under_the_root_folder() {
        assert!(under("/Users/x/.claude", "/"));
        assert!(under("/", "/"));
        assert!(!under("Users", "/"));
    }
}
