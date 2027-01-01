use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tokio::process::Command;

/// Builds the Go peer once per test process.
fn peer_binary() -> &'static PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("muxpeer");
        let tmp = out.with_extension(std::process::id().to_string());
        let status = std::process::Command::new("go")
            .args(["build", "-o"])
            .arg(&tmp)
            .arg("./internal/runner/runnertest/muxpeer")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.."))
            .status()
            .expect("go build");
        assert!(status.success(), "go build muxpeer");
        std::fs::rename(&tmp, &out).expect("rename muxpeer");
        out
    })
}

/// The Go peer on the socket at `sock`, killed when dropped.
pub(crate) fn peer(sock: &Path) -> Command {
    let mut command = Command::new(peer_binary());
    command.arg("-sock").arg(sock).kill_on_drop(true);
    command
}
