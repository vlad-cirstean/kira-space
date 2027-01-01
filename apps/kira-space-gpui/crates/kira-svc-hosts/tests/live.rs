//! Silence is never idle.

use kira_runner_proto::message::SessionInfo;
use kira_svc_hosts::live::{Answer, Refusal, listed, refusal, sessions, verdict};

fn session(running: bool) -> SessionInfo {
    SessionInfo {
        running,
        ..SessionInfo::default()
    }
}

#[test]
fn an_unknown_answer_refuses() {
    let idle = sessions(Some(&[session(false)]));
    for unknown in [sessions(None), listed(false, "")] {
        assert_eq!(unknown, Answer::Silent);
        let all = verdict([idle, unknown, idle]);
        assert_eq!(refusal(all), Some(Refusal::RunnerSilent));
    }
    assert_eq!(refusal(verdict([])), Some(Refusal::RunnerSilent));
    assert_eq!(refusal(verdict([idle, listed(true, "")])), None);
}

#[test]
fn one_busy_daemon_wins() {
    let half = listed(false, "0.4.10 s1 agent t1 pid 7 up 3s\n");
    assert_eq!(half, Answer::Busy);
    assert_eq!(
        refusal(verdict([sessions(None), half])),
        Some(Refusal::SessionsLive)
    );
    assert_eq!(
        sessions(Some(&[session(false), session(true)])),
        Answer::Busy
    );
}
