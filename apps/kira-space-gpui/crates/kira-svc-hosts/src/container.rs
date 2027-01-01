//! The layout of a host's container, shared with the image (`images/user.Dockerfile`) and the
//! runner, every argument list run in one, and the readers of what comes back. Containers and
//! volumes of the released app keep these names, so they are taken over as they are.

use std::fmt;

/// The work volume: repositories, worktrees, task folders, runner state.
pub const WORK_DIR: &str = "/kira/work";
/// The home volume, where the agent stays signed in.
pub const HOME_DIR: &str = "/home/kira";
pub(crate) const OPT_DIR: &str = "/opt/kira";
/// Owner of the host user and of every file put into the container.
pub const HOST_UID: u64 = 1000;
pub const USER_ARG: &str = "1000:1000";
/// Seconds a container gets to end on stop.
pub const STOP_AFTER_SECS: i32 = 10;

/// Labels of the containers and volumes Kira owns. The Docker restore tracker skips `kira.host`.
pub const LABEL_HOST: &str = "kira.host";
pub const LABEL_SPACE: &str = "kira.space";

/// Names what the image lacks: a host runs git for the agent, curl and env for hooks.
const CHECK_SCRIPT: &str =
    "for t in git curl env; do command -v $t >/dev/null 2>&1 || echo $t; done";

pub fn name(host_id: &str) -> String {
    format!("kira-host-{host_id}")
}

/// The work and the home volume.
pub fn volumes(host_id: &str) -> (String, String) {
    let name = name(host_id);
    (format!("{name}-work"), format!("{name}-home"))
}

pub fn labels(host_id: &str) -> [(&'static str, String); 2] {
    [
        (LABEL_HOST, host_id.to_owned()),
        (LABEL_SPACE, "1".to_owned()),
    ]
}

/// The command the container runs for as long as it is up.
pub fn command() -> [String; 2] {
    [format!("{OPT_DIR}/bin/kira-runner"), "idle".to_owned()]
}

/// The container's environment. The image's own `PATH` stays behind Kira's folder; nothing of this
/// machine goes in.
pub fn environment<'a>(image_env: impl IntoIterator<Item = &'a str>) -> [String; 3] {
    let mut path = format!("{OPT_DIR}/bin");
    for value in image_env
        .into_iter()
        .filter_map(|entry| entry.strip_prefix("PATH="))
    {
        path.push(':');
        path.push_str(value);
    }
    [
        format!("HOME={HOME_DIR}"),
        "USER=kira".to_owned(),
        format!("PATH={path}"),
    ]
}

/// The folder holding one version's runner program per folder.
pub fn programs_dir() -> String {
    format!("{OPT_DIR}/runner")
}

/// The program of runner version `version`; versions sit side by side.
pub fn runner_path(version: &str) -> String {
    format!("{}/{version}/kira-runner", programs_dir())
}

/// The folder holding one version's runner state per folder.
pub fn runner_home() -> String {
    format!("{WORK_DIR}/runner")
}

fn exec(host_id: &str, user: bool, command: &[&str]) -> Vec<String> {
    let mut args = vec!["exec".to_owned()];
    if user {
        args.extend(["-u".to_owned(), USER_ARG.to_owned()]);
    }
    args.push(name(host_id));
    args.extend(command.iter().map(|&arg| arg.to_owned()));
    args
}

/// Exit 0 when the container holds `version`'s runner, 1 when it does not.
pub fn has_runner_args(host_id: &str, version: &str) -> Vec<String> {
    exec(host_id, false, &["test", "-x", &runner_path(version)])
}

/// Prints each missing tool, see [`missing_tools`].
pub fn check_args(host_id: &str) -> Vec<String> {
    exec(host_id, true, &["sh", "-c", CHECK_SCRIPT])
}

/// The link to the daemon of `version`. Agents live in the daemon, so they outlive this process.
pub fn link_args(host_id: &str, version: &str) -> Vec<String> {
    let mut args = vec!["exec".to_owned(), "-i".to_owned()];
    args.extend(["-u".to_owned(), USER_ARG.to_owned(), name(host_id)]);
    args.extend([runner_path(version), "--stdio".to_owned()]);
    args.extend(["--state".to_owned(), format!("{}/{version}", runner_home())]);
    args
}

/// Every running session of every daemon in the container, asked through `own`'s program.
pub fn list_args(host_id: &str, own: &str) -> Vec<String> {
    let home = runner_home();
    exec(host_id, true, &[&runner_path(own), "list", "--home", &home])
}

/// Ends the sessions of daemons older than release `below`, through `own`'s program.
pub fn stop_older_args(host_id: &str, own: &str, below: &str) -> Vec<String> {
    let (programs, home) = (programs_dir(), runner_home());
    exec(
        host_id,
        true,
        &[
            &runner_path(own),
            "stop",
            "--below",
            below,
            "--programs",
            &programs,
            "--home",
            &home,
        ],
    )
}

/// The versions holding a running session: the first field of each line of `kira-runner list`.
pub fn live_versions(stdout: &str) -> Vec<String> {
    let mut versions: Vec<String> = Vec::new();
    for version in stdout
        .lines()
        .filter_map(|line| line.split_whitespace().next())
    {
        if !versions.iter().any(|known| known == version) {
            versions.push(version.to_owned());
        }
    }
    versions
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopped {
    pub version: String,
    /// `None` for a daemon ended without saying how many sessions it held.
    pub sessions: Option<usize>,
}

/// A line of the stop command that starts with a version, split after it.
fn version_line(line: &str) -> Option<(&str, &str)> {
    let (version, rest) = line.split_once(": ")?;
    let shaped = version.starts_with(|c: char| c.is_ascii_digit())
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c));
    shaped.then_some((version, rest))
}

/// The stdout of the stop command: `<version>: stopped <count>`.
pub fn stopped(stdout: &str) -> Vec<Stopped> {
    stdout
        .lines()
        .filter_map(version_line)
        .filter_map(|(version, rest)| {
            let count = rest.strip_prefix("stopped")?.trim();
            Some(Stopped {
                version: version.to_owned(),
                sessions: count.parse().ok(),
            })
        })
        .collect()
}

/// The versions the stop command's stderr says it could not stop. The reason is dropped: it is not
/// Kira's text.
pub fn not_stopped(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter_map(version_line)
        .map(|(version, _)| version.to_owned())
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The image lacks these tools.
    Missing(Vec<String>),
    /// The image is not a Linux one.
    NotLinux { os: String, arch: String },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(tools) => write!(f, "image has no {}", tools.join(", ")),
            Self::NotLinux { os, arch } => {
                write!(f, "container image is {os}/{arch}, hosts run linux")
            }
        }
    }
}

impl std::error::Error for Refusal {}

/// Reads the output of [`check_args`].
pub fn missing_tools(stdout: &str) -> Result<(), Refusal> {
    let missing: Vec<String> = stdout.split_whitespace().map(str::to_owned).collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(Refusal::Missing(missing))
    }
}

pub fn check_linux(os: &str, arch: &str) -> Result<(), Refusal> {
    if os == "linux" {
        Ok(())
    } else {
        Err(Refusal::NotLinux {
            os: os.to_owned(),
            arch: arch.to_owned(),
        })
    }
}
