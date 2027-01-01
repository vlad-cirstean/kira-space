//! A program started with SIGHUP ignored must still end its terminal's child with a hang-up.

use std::env;
use std::ffi::OsString;
use std::os::unix::process::ExitStatusExt as _;
use std::process::Command;

use kira_process::{Signal, pty, run::own_env, signal_group};

const IGNORING: &str = "KIRA_TEST_HANGUP_IGNORED";

#[tokio::test]
async fn a_terminal_child_ends_at_a_hang_up_this_process_ignores() {
    // Runs itself again under a shell that ignores the hang-up, which `exec` hands down.
    if env::var_os(IGNORING).is_none() {
        let status = Command::new("sh")
            .args(["-c", r#"trap "" HUP; exec "$0" "$@""#])
            .arg(env::current_exe().expect("own program"))
            .env(IGNORING, "1")
            .status()
            .expect("sh");
        assert!(status.success(), "{status}");
        return;
    }
    let argv = [OsString::from("sleep"), OsString::from("30")];
    let mut terminal = pty::spawn(&argv, own_env(), None, 80, 24).expect("pty");
    signal_group(terminal.pid, Signal::HUP).expect("hang-up");
    let status = terminal.child.wait().await.expect("wait");
    assert_eq!(status.signal(), Some(Signal::HUP.as_raw()));
}
