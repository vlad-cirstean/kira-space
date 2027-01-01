//! Readers of what the runner's commands print in a container.

use kira_svc_hosts::container::{Stopped, live_versions, not_stopped, stopped};

#[test]
fn list_and_stop_output() {
    let list = "0.4.9 s1 agent t1 pid 7 up 3s\n0.4.9 s2 other - pid 8 up 1m\n\n0.4.11 s3 x y\n";
    assert_eq!(live_versions(list), ["0.4.9", "0.4.11"]);
    let out = "0.4.8: stopped 2\n0.4.9: stopped\nnoise\n";
    let one = |version: &str, sessions| Stopped {
        version: version.to_owned(),
        sessions,
    };
    assert_eq!(stopped(out), [one("0.4.8", Some(2)), one("0.4.9", None)]);
    let err = "0.4.7: still runs after SIGKILL\nkira-runner: no home\n";
    assert_eq!(not_stopped(err), ["0.4.7"]);
}
