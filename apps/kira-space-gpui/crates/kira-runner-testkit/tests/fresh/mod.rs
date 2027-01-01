//! A released daemon in a folder of its own.

use kira_runner_testkit::proc::Proc;
use kira_runner_testkit::program::Kind;
use tempfile::TempDir;

/// The folder comes first: bindings drop in reverse, so the daemon is stopped while its folder
/// still names it.
pub(crate) async fn daemon() -> (TempDir, Proc) {
    let temp = tempfile::tempdir().expect("temp dir");
    let proc = Proc::new(temp.path(), Kind::Released)
        .await
        .expect("daemon");
    (temp, proc)
}
