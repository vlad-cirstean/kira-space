//! Stopping every session, over a link and from the command line.

#[cfg(test)]
mod linked;
#[cfg(test)]
mod serial;

#[cfg(test)]
mod cases {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::fs;
    use std::os::unix::fs::DirBuilderExt as _;
    use std::time::Duration;

    use kira_process::{Group, Kill, Options, Sink, Stdin, own_env};
    use kira_runner_client::Conn;
    use kira_runner_client::daemon::{STATE_FILE, lock_free};
    use kira_runner_proto::message::{MODE_PTY, SessionInfo, SpawnSpec, TAG_AGENT, TAG_RUN, Tag};
    use kira_runner_testkit::client::{pipe_spec, wait_for};
    use kira_runner_testkit::proc::{Proc, no_stray_groups, pgids};
    use kira_runner_testkit::program::{self, Kind};
    use tempfile::TempDir;
    use tokio_util::sync::CancellationToken;

    use crate::linked::linked;
    use crate::serial::test;

    const GRACE: Duration = Duration::from_millis(300);
    const LIMIT: Duration = Duration::from_secs(15);

    fn agent_tag() -> Tag {
        Tag {
            kind: TAG_AGENT.to_owned(),
            owner: "t1".to_owned(),
            title: "claude".to_owned(),
        }
    }

    /// Three running sessions: a PTY agent, a pipe run that ignores the hangup (so the stop must
    /// kill it after the grace) and an untagged orphan.
    fn specs() -> [SpawnSpec; 3] {
        let agent = SpawnSpec {
            session: "agent1".to_owned(),
            mode: MODE_PTY.to_owned(),
            argv: vec!["cat".to_owned()],
            cols: 80,
            rows: 24,
            tag: agent_tag(),
            ..SpawnSpec::default()
        };
        let mut stubborn = pipe_spec("run1", "trap \"\" HUP; sleep 600");
        stubborn.tag = Tag {
            kind: TAG_RUN.to_owned(),
            owner: "r1".to_owned(),
            ..Tag::default()
        };
        [agent, stubborn, pipe_spec("orphan1", "sleep 600")]
    }

    /// A daemon with the three sessions running. Dropping it stops the daemon before its folder
    /// goes.
    async fn started() -> (Proc, TempDir) {
        let temp = tempfile::tempdir().expect("temp dir");
        let proc = Proc::new(temp.path(), Kind::Released)
            .await
            .expect("daemon");
        linked(&proc.transport(), "chaos", async |conn| {
            for spec in specs() {
                conn.start(spec).await.expect("start");
            }
        })
        .await;
        (proc, temp)
    }

    async fn running(conn: &Conn) -> Vec<SessionInfo> {
        let mut sessions = conn.list().await.expect("list");
        sessions.retain(|session| session.running);
        sessions
    }

    /// `List` carries tag, pid and start time, and a tag survives a daemon restart.
    async fn tags() {
        let (proc, _temp) = started().await;
        let before: HashMap<String, SessionInfo> =
            linked(&proc.transport(), "chaos", async |conn| {
                running(conn)
                    .await
                    .into_iter()
                    .map(|info| (info.session.clone(), info))
                    .collect()
            })
            .await;
        assert_eq!(before["agent1"].tag, agent_tag());
        assert_eq!(before["run1"].tag.kind, TAG_RUN);
        assert_eq!(before["orphan1"].tag, Tag::default());
        for info in before.values() {
            assert!(info.pid > 0 && info.start_ms > 0, "{info:?}");
        }
        let groups = pgids(&proc.state);
        proc.kill().await.expect("kill");
        // This dial starts a daemon that reloads the journals.
        linked(&proc.transport(), "chaos", async |conn| {
            let all = conn.list().await.expect("list after restart");
            assert_eq!(all.len(), 3, "{all:?}");
            for info in all {
                assert!(!info.running, "{info:?} runs after the daemon restart");
                assert_eq!(info.tag, before[&info.session].tag, "{}", info.session);
            }
        })
        .await;
        no_stray_groups(&groups).await.expect("no stray group");
    }

    /// Hangs up what listens and kills what ignores the hangup after the grace.
    async fn stop() {
        let (proc, _temp) = started().await;
        let groups = pgids(&proc.state);
        assert_eq!(groups.len(), 3, "{groups:?}");
        linked(&proc.transport(), "chaos", async |conn| {
            let ids = conn.stop_all(GRACE, false).await.expect("stop");
            assert_eq!(ids, ["agent1", "orphan1", "run1"]);
            let left = running(conn).await;
            assert!(left.is_empty(), "still running: {left:?}");
            no_stray_groups(&groups).await.expect("no stray group");
            let again = conn.stop_all(GRACE, false).await.expect("second stop");
            assert!(again.is_empty(), "{again:?}");
        })
        .await;
    }

    async fn daemon_gone(proc: &Proc) {
        wait_for(LIMIT, "the daemon to exit", || lock_free(&proc.state))
            .await
            .expect("daemon exit");
    }

    /// With `exit` the daemon closes after the answer.
    async fn exit() {
        let (proc, _temp) = started().await;
        let groups = pgids(&proc.state);
        linked(&proc.transport(), "chaos", async |conn| {
            conn.stop_all(GRACE, true).await.expect("stop");
        })
        .await;
        daemon_gone(&proc).await;
        assert!(!proc.state.join(STATE_FILE).exists(), "state.json is left");
        no_stray_groups(&groups).await.expect("no stray group");
    }

    /// The exit code and the output of the released `kira-runner`.
    async fn cli(args: &[&str]) -> (i32, String) {
        let runner = program::runner(Kind::Released).await.expect("runner");
        let argv: Vec<OsString> = std::iter::once(runner.into_os_string())
            .chain(args.iter().map(OsString::from))
            .collect();
        let mut out = Vec::new();
        let mut keep = |bytes: &[u8]| out.extend_from_slice(bytes);
        let options = Options {
            dir: None,
            env: own_env(),
            group: Group::Group,
            stdin: Stdin::Null,
            stdout: Sink::Each(&mut keep),
            stderr: Sink::Null,
            timeout: Some(LIMIT * 4),
            grace: Duration::from_secs(1),
            kill: Kill::Term,
            on_start: None,
        };
        let exit = kira_process::run(&CancellationToken::new(), &argv, options)
            .await
            .expect("kira-runner runs");
        (exit.code, String::from_utf8_lossy(&out).trim().to_owned())
    }

    /// `kira-runner list` and `kira-runner stop` reach every running daemon under a home.
    async fn command() {
        let (proc, _temp) = started().await;
        let groups = pgids(&proc.state);
        let home = proc.launcher.home.to_str().expect("a UTF-8 path");
        // A version folder with no daemon.
        fs::DirBuilder::new()
            .mode(0o700)
            .create(proc.launcher.home.join("stale"))
            .expect("stale folder");
        let (code, list) = cli(&["list", "--home", home]).await;
        assert_eq!(code, 0, "{list}");
        let lines: Vec<&str> = list.lines().collect();
        let starts = [
            "chaos agent1 agent t1 pid ",
            "chaos orphan1 other - pid ",
            "chaos run1 run r1 pid ",
        ];
        assert_eq!(lines.len(), starts.len(), "{list}");
        for (line, start) in lines.iter().zip(starts) {
            assert!(line.starts_with(start), "{list}");
        }
        let (code, out) = cli(&["stop", "--home", home, "--grace", "300ms"]).await;
        assert_eq!((code, out.as_str()), (0, "chaos: stopped 3"));
        daemon_gone(&proc).await;
        no_stray_groups(&groups).await.expect("no stray group");
    }

    #[test]
    fn stop_all() {
        test(async || {
            tags().await;
            stop().await;
            exit().await;
            command().await;
        });
    }
}
