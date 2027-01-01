use std::path::{Path, PathBuf};

use tokio::process::Command;
use tokio::sync::OnceCell;

#[path = "../../../kira-runner-testkit/src/gobuild.rs"]
mod gobuild;

/// Builds the Go peer once per test process.
async fn peer_binary() -> &'static PathBuf {
    static BIN: OnceCell<PathBuf> = OnceCell::const_new();
    BIN.get_or_init(|| async {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("muxpeer");
        gobuild::build("./internal/runner/runnertest/muxpeer", &out)
            .await
            .expect("go build muxpeer");
        out
    })
    .await
}

/// The Go peer on the socket at `sock`, killed when dropped.
pub(crate) async fn peer(sock: &Path) -> Command {
    let mut command = Command::new(peer_binary().await);
    command.arg("-sock").arg(sock).kill_on_drop(true);
    command
}
