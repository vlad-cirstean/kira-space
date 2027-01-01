//! `Launcher::stop_older` and `kira-runner stop --below` against the released Go runner, installed
//! under older version names.

#[cfg(test)]
mod harness;
#[cfg(test)]
mod linked;

#[cfg(test)]
mod cases {
    use std::ffi::{OsStr, OsString};
    use std::fs;
    use std::os::unix::fs::DirBuilderExt as _;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use kira_files::lock::try_lock;
    use kira_process::own_env;
    use kira_runner_client::daemon::{LOCK_FILE, STATE_FILE, lock_free};
    use kira_runner_client::{BIN_NAME, FIRST_RUST, Launcher, Older, StopFailure};
    use kira_runner_testkit::client::{options, pipe_spec};
    use kira_runner_testkit::proc::{daemon_pid, no_stray_groups, pgids, stop};
    use kira_runner_testkit::program::{Kind, built, runner};
    use rustix::process::{Pid, Signal, kill_process};
    use tokio_util::sync::CancellationToken;

    use crate::harness::{capture, test};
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
        let exe = launcher(home, version).await.install().expect("install");
        start(home, version, exe, session).await
    }

    /// Like [`daemon`], with the program in `programs` and only the state under `home`, as a host
    /// container keeps them.
    async fn apart(home: &Path, programs: &Path, version: &str) -> Daemon {
        let exe = folder(programs, version).join(BIN_NAME);
        let source = runner(Kind::Released).await.expect("runner");
        fs::copy(source, &exe).expect("program");
        folder(home, version);
        start(home, version, exe, true).await
    }

    async fn launcher(home: &Path, version: &str) -> Launcher {
        Launcher {
            home: home.to_owned(),
            version: version.to_owned(),
            source: runner(Kind::Released).await.expect("runner"),
            options: options(),
        }
    }

    async fn start(home: &Path, version: &str, exe: PathBuf, session: bool) -> Daemon {
        let launcher = launcher(home, version).await;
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
            .stop_older(&cancel, &FIRST_RUST, GRACE, None)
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
            .stop_older(&cancel, &FIRST_RUST, GRACE, None)
            .await
            .expect("stop older");
        assert!(again.is_empty(), "{again:?}");
    }

    async fn below(args: &[&OsStr]) -> (i32, String, String) {
        let program = built("suite-runner").expect("runner").into_os_string();
        let mut argv = vec![program, OsString::from("stop")];
        argv.extend(["--below", "0.4.10", "--grace", "300ms"].map(OsString::from));
        argv.extend(args.iter().map(OsString::from));
        capture(&argv, None, own_env()).await
    }

    async fn command_stops_older_with_programs_apart() {
        let home = tempfile::tempdir().expect("home");
        let programs = tempfile::tempdir().expect("programs");
        let (home, programs) = (home.path(), programs.path());
        let older = apart(home, programs, "0.4.9").await;
        let hung = apart(home, programs, "0.4.8").await;
        let first = apart(home, programs, "0.4.10").await;
        let later = apart(home, programs, "0.4.11").await;
        let pid = daemon_pid(&hung.0).and_then(Pid::from_raw).expect("pid");
        kill_process(pid, Signal::STOP).expect("suspend");

        let at_home = [OsStr::new("--home"), home.as_os_str()];
        // Without the program folder the pid check cannot pass, so nothing is signalled.
        let (code, out, err) = below(&at_home).await;
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (
                1,
                "0.4.9: stopped 1",
                "0.4.8: did not answer and its process runs another program"
            )
        );
        let mut with_programs = at_home.to_vec();
        with_programs.extend([OsStr::new("--programs"), programs.as_os_str()]);
        let (code, out, err) = below(&with_programs).await;
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (0, "0.4.8: stopped", "")
        );
        for gone in [&older, &hung] {
            assert!(lock_free(&gone.0), "{:?} still runs", gone.0);
        }
        for kept in [&first, &later] {
            assert!(!lock_free(&kept.0), "{:?} was stopped", kept.0);
        }
    }

    #[test]
    fn stop_below() {
        test(command_stops_older_with_programs_apart);
    }

    #[test]
    fn stop_older() {
        test(older_are_stopped);
    }
}
