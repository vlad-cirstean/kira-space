//! Builds the Go programs the runner tests talk to. `kira-runner-proto`'s tests include this file
//! by path, since a `runner` crate may not depend on a `test` crate, so it names only
//! `kira-process`, `tokio-util` and `std`.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kira_process::{Group, Kill, Options, Sink, Stdin, own_env, run};
use tokio_util::sync::CancellationToken;

/// A worktree of the pinned reference commit. Unset means this checkout.
pub(crate) const REFERENCE_DIR: &str = "KIRA_REFERENCE_DIR";

const BUILD_LIMIT: Duration = Duration::from_secs(600);

/// The tree the Go programs are built from.
pub(crate) fn source_dir() -> io::Result<PathBuf> {
    let Some(dir) = std::env::var_os(REFERENCE_DIR).filter(|dir| !dir.is_empty()) else {
        // Both including crates sit at the same depth.
        return Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.."));
    };
    let dir = PathBuf::from(dir);
    if !dir.is_absolute() || !dir.join("go.mod").is_file() {
        return Err(io::Error::other(format!(
            "{REFERENCE_DIR}={}: want the absolute path of a checkout",
            dir.display()
        )));
    }
    Ok(dir)
}

/// Builds the Go package into `out`, by way of a temporary name and a rename, so that a test
/// process running beside this one never sees half a program.
pub(crate) async fn build(package: &str, out: &Path) -> io::Result<()> {
    let source = source_dir()?;
    let mut partial = out.as_os_str().to_owned();
    partial.push(format!(".{}", std::process::id()));
    let argv: Vec<OsString> = vec![
        "go".into(),
        "build".into(),
        "-o".into(),
        partial.clone(),
        package.into(),
    ];
    let mut env = own_env();
    env.push(("CGO_ENABLED".into(), "0".into()));
    let mut stderr = Vec::new();
    let mut collect = |bytes: &[u8]| stderr.extend_from_slice(bytes);
    let exit = run(
        &CancellationToken::new(),
        &argv,
        Options {
            dir: Some(&source),
            env,
            group: Group::Group,
            stdin: Stdin::Null,
            stdout: Sink::Null,
            stderr: Sink::Each(&mut collect),
            timeout: Some(BUILD_LIMIT),
            grace: Duration::from_secs(5),
            kill: Kill::Term,
            on_start: None,
        },
    )
    .await?;
    if exit.code != 0 {
        return Err(io::Error::other(format!(
            "go build {package} in {} (set {REFERENCE_DIR} to a tree that has it): {}",
            source.display(),
            String::from_utf8_lossy(&stderr).trim()
        )));
    }
    std::fs::rename(&partial, out)
}
