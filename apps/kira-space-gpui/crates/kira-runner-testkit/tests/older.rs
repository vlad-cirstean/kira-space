//! `Launcher::stop_older` against the released Go runner, installed under older version names.

#[cfg(test)]
mod harness;
#[cfg(test)]
mod linked;

#[cfg(test)]
mod cases {
    use std::fs;
    use std::os::unix::fs::DirBuilderExt as _;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use kira_files::lock::try_lock;
    use kira_runner_client::daemon::{LOCK_FILE, STATE_FILE, lock_free};
    use kira_runner_client::{FIRST_RUST, Launcher, Older, StopFailure};
    use kira_runner_testkit::client::{options, pipe_spec};
    use kira_runner_testkit::proc::{daemon_pid, no_stray_groups, pgids, stop};
    use kira_runner_testkit::program::{Kind, runner};
    use rustix::process::{Pid, Signal, kill_process};
    use tokio_util::sync::CancellationToken;

    use crate::harness::test;
    use crate::linked::linked;

    const GRACE: Duration = Duration::from_millis(300);

    /// A Go daemon of `version` under `home`, with a running session when `session`. Dropping it
    /// ends the daemon.
    struct Daemon(PathBuf);

    impl Drop for Daemon {
        fn drop(&mut self) {
            stop(&self.0);
        }
    }

    async fn daemon(home: &Path, version: &str, session: bool) -> Daemon {
        let launcher = Launcher {
            home: home.to_owned(),
            version: version.to_owned(),
            source: runner(Kind::Released).await.expect("runner"),
            options: options(),
        };
        let exe = launcher.install().expect("install");
        let daemon = Daemon(launcher.dir(version));
        let transport = launcher.transport(std::future::ready(Ok(exe)));
        linked(&transport, "older", async |conn| {
            if session {
                conn.start(pipe_spec("s1", "exec sleep 600"))
                    .await
                    .expect("start");
            }
        })
        .await;
        daemon
    }

    fn stopped(version: &str, outcome: Result<Option<usize>, StopFailure>) -> Older {
        Older {
            version: version.to_owned(),
            outcome,
        }
    }

    fn folder(home: &Path, version: &str) -> PathBuf {
        let dir = home.join(version);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .expect("version folder");
        dir
    }

    async fn older_are_stopped() {
        let home = tempfile::tempdir().expect("home");
        let home = home.path();
        let live = daemon(home, "0.4.9", true).await;
        let idle = daemon(home, "0.4.8", false).await;
        let hung = daemon(home, "0.3.9", true).await;
        let first = daemon(home, "0.4.10", true).await;
        let build = daemon(home, "dev", false).await;

        // Held by this process, with the pid of another version's runner in `state.json`.
        let foreign = folder(home, "0.4.7");
        let foreign_lock = try_lock(&foreign.join(LOCK_FILE)).expect("lock");
        let spared = daemon_pid(&first.0).expect("pid");
        fs::write(foreign.join(STATE_FILE), format!("{{\"pid\":{spared}}}")).expect("state");
        // Held, and naming no process.
        let nameless = folder(home, "0.4.6");
        let nameless_lock = try_lock(&nameless.join(LOCK_FILE)).expect("lock");

        let groups: Vec<i32> = [&live, &hung].iter().flat_map(|d| pgids(&d.0)).collect();
        let pid = daemon_pid(&hung.0).and_then(Pid::from_raw).expect("pid");
        kill_process(pid, Signal::STOP).expect("suspend");

        let launcher = Launcher {
            home: home.to_owned(),
            version: "0.4.10".to_owned(),
            source: PathBuf::new(),
            options: options(),
        };
        let cancel = CancellationToken::new();
        let answer = launcher
            .stop_older(&cancel, &FIRST_RUST, GRACE)
            .await
            .expect("stop older");
        assert_eq!(
            answer,
            [
                stopped("0.3.9", Ok(None)),
                stopped("0.4.6", Err(StopFailure::NoPid)),
                stopped("0.4.7", Err(StopFailure::OtherProgram)),
                stopped("0.4.8", Ok(Some(0))),
                stopped("0.4.9", Ok(Some(1))),
            ]
        );
        for gone in [&live, &idle, &hung] {
            assert!(lock_free(&gone.0), "{:?} still runs", gone.0);
        }
        for kept in [&first, &build] {
            assert!(!lock_free(&kept.0), "{:?} was stopped", kept.0);
        }
        no_stray_groups(&groups).await.expect("no stray group");

        drop((foreign_lock, nameless_lock));
        let again = launcher
            .stop_older(&cancel, &FIRST_RUST, GRACE)
            .await
            .expect("stop older");
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn stop_older() {
        test(older_are_stopped);
    }
}
