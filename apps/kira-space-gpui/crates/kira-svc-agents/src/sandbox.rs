//! What an agent needs inside a confined run, and the tool denials that back the profile.
//!
//! Nothing here reads a file: the spellings of a path are passed in.

use std::path::{Path, PathBuf};

pub trait Sandboxed: Send + Sync {
    /// What the agent itself needs; `bin` is the resolved CLI, `None` when it was not found.
    fn sandbox_needs(&self, home: &Path, bin: Option<&Path>) -> SandboxNeeds;
    /// The denials, the only layer off macOS.
    fn sandbox_denies(&self, input: &SandboxDenyInput, spellings: Spellings<'_>) -> Vec<String>;
    /// The hosts a run with the network off may reach.
    fn api_hosts(&self, getenv: &dyn Fn(&str) -> Option<String>) -> ApiHosts;
}

/// Every way a path may be named: itself, and its resolved form when that differs.
pub type Spellings<'a> = &'a dyn Fn(&Path) -> Vec<PathBuf>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApiHosts {
    pub exact: Vec<String>,
    /// Domain suffixes; each also matches its subdomains.
    pub suffixes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SandboxNeeds {
    /// The read-only install tree of the CLI.
    pub install_prefix: Option<PathBuf>,
    /// Config folders in the home that the agent reads and writes.
    pub config_dirs: Vec<PathBuf>,
    /// Config file prefixes in the home that the agent reads and writes.
    pub config_files: Vec<String>,
    /// Files never written, relative to the first config folder.
    pub protect_files: Vec<PathBuf>,
    /// Folders never written, relative to the first config folder: hooks run unconfined.
    pub protect_dirs: Vec<PathBuf>,
    pub quiet_env: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SandboxDenyInput {
    /// Denies every edit; else edits under `read` are denied.
    pub read_only: bool,
    pub read: Vec<PathBuf>,
    /// False when the owner closed the open web.
    pub network_on: bool,
    /// Denies reads of the credential stores under `home`.
    pub harden: bool,
    pub home: Option<PathBuf>,
}

/// The credential folders a hardened run never reads.
pub fn harden_read_dirs(home: &Path) -> Vec<PathBuf> {
    [".ssh", ".aws", ".config/gcloud", ".kube"]
        .map(|dir| home.join(dir))
        .to_vec()
}

/// The credential files a hardened run never reads.
pub fn harden_read_files(home: &Path) -> Vec<PathBuf> {
    [
        ".docker/config.json",
        ".cargo/credentials",
        ".cargo/credentials.toml",
        ".config/git/credentials",
    ]
    .map(|file| home.join(file))
    .to_vec()
}

/// The `Edit` entry of a path pattern. One leading slash more than the pattern's own makes an
/// absolute path.
pub fn edit_entry(pattern: &str) -> String {
    format!("Edit(/{pattern})")
}

/// The denials both providers return, in Kira's tool vocabulary.
pub fn sandbox_denies(input: &SandboxDenyInput, spellings: Spellings<'_>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if input.read_only {
        out.extend(["Edit", "Write", "NotebookEdit"].map(str::to_owned));
    } else {
        out.extend(
            input
                .read
                .iter()
                .map(|root| edit_entry(&format!("{}/**", root.display()))),
        );
    }
    if !input.network_on {
        out.extend(["WebFetch", "WebSearch"].map(str::to_owned));
    }
    if let Some(home) = input.home.as_deref().filter(|_| input.harden) {
        for dir in harden_read_dirs(home) {
            for name in spellings(&dir) {
                out.push(format!("Read(/{}/**)", name.display()));
            }
        }
        for file in harden_read_files(home) {
            for name in spellings(&file) {
                out.push(format!("Read(/{})", name.display()));
            }
        }
    }
    out
}

/// The read-only install tree of a resolved CLI: its folder, or the parent when that folder is
/// `bin`.
pub fn install_prefix(bin: &Path) -> Option<PathBuf> {
    let dir = bin.parent()?;
    if dir.file_name().is_some_and(|name| name == "bin") {
        return dir.parent().map(Path::to_path_buf);
    }
    Some(dir.to_path_buf())
}
