//! Terminals on a real PTY. Without one these fail; a missing shell skips its case.

#[cfg(test)]
mod common;

#[cfg(test)]
mod cases {
    use std::ffi::OsString;
    use std::sync::Arc;
    use std::time::Duration;

    use bytes::Bytes;
    use kira_process::locate::look_path;
    use kira_process::run::own_env;
    use kira_svc_terminal::args::Kind;
    use kira_svc_terminal::backend::{CloseCause, Size, Timings};
    use kira_svc_terminal::local::LocalPty;
    use kira_svc_terminal::session::Session;
    use kira_svc_terminal::shell::{self, App};
    use tokio::time::{sleep, timeout};

    use super::common::{Fixture, LIMIT, fixture};

    fn installed(name: &str) -> bool {
        look_path(name, std::env::var_os("PATH").as_deref()).is_some()
    }

    /// `name` running `command`, or else interactive, with an empty home.
    fn pty(fixture: &Fixture, timings: Timings, name: &str, command: &str) -> Arc<LocalPty> {
        let path = std::env::var_os("PATH");
        let shell = look_path(name, path.as_deref()).expect("shell on PATH");
        let mut env = own_env();
        env.push((OsString::from("HOME"), fixture.home.path().into()));
        let app = App {
            name: "Kira Space",
            version: "test",
        };
        let (argv, env) = shell::local(&shell, command, env, app, Vec::new());
        let dir = Some(fixture.home.path());
        let size = Size { cols: 80, rows: 24 };
        Arc::new(LocalPty::spawn(&argv, env, dir, size, timings).expect("a PTY"))
    }

    /// An interactive shell as terminal `t` of window `w`.
    async fn shell_in(fixture: &Fixture, timings: Timings, name: &str) -> Arc<Session> {
        let backend = pty(fixture, timings, name, "");
        fixture.run("t", "w", backend, Kind::Shell).await
    }

    async fn type_in(fixture: &Fixture, id: &str, line: &str) {
        let line = Bytes::from(format!("{line}\n"));
        fixture.registry.write(id, line).await.unwrap();
    }

    #[tokio::test]
    async fn a_shell_starts_in_its_folder_takes_a_size_and_exits_once() {
        let fixture = fixture(Timings::default());
        let session = shell_in(&fixture, Timings::default(), "bash").await;
        let events = fixture.window("w");
        let size = Size {
            cols: 100,
            rows: 30,
        };
        fixture.registry.resize("t", size).await.unwrap();
        type_in(&fixture, "t", "pwd; stty size").await;
        let home = fixture.home.path().canonicalize().unwrap();
        events.until(home.to_str().unwrap()).await;
        events.until("30 100").await;
        type_in(&fixture, "t", "mkdir sub && cd sub && echo MOVED-$((1+1))").await;
        events.until("MOVED-2").await;
        assert_eq!(session.folder().await, home.join("sub"));
        type_in(&fixture, "t", "exit").await;
        super::common::until(|| fixture.registry.session("t").is_none()).await;
        sleep(Duration::from_millis(100)).await;
        assert_eq!(events.exits(), [0]);

        let sent = events.all().len();
        session.write("echo late\n".into()).await.unwrap();
        type_in(&fixture, "t", "echo late").await;
        session.close(CloseCause::User).await;
        sleep(Duration::from_millis(100)).await;
        assert_eq!(events.all().len(), sent);
    }

    #[tokio::test]
    async fn a_command_gives_its_output_and_its_own_exit_code() {
        let fixture = fixture(Timings::default());
        let pty = pty(&fixture, Timings::default(), "bash", "printf ready; exit 7");
        fixture.run("t", "w", pty, Kind::Shell).await;
        let events = fixture.window("w");
        super::common::until(|| !events.exits().is_empty()).await;
        assert!(events.text().contains("ready"));
        assert_eq!(events.exits(), [7]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_slow_reader_still_gets_all_of_an_exited_shells_output() {
        let fixture = fixture(Timings::default());
        let command = "seq 1 3000; echo END-$((1+1))";
        let pty = pty(&fixture, Timings::default(), "bash", command);
        let reserved = fixture.registry.reserve("t", "w").unwrap();
        let slow = Duration::from_millis(300);
        let (_session, end) = fixture.start(reserved, pty, Kind::Shell, slow).await;
        timeout(LIMIT, end).await.unwrap();
        assert!(fixture.window("w").text().contains("END-2"));
    }

    #[tokio::test]
    async fn closing_twice_reports_one_exit_and_a_later_write_is_nothing() {
        let fixture = fixture(Timings::default());
        let session = shell_in(&fixture, Timings::default(), "bash").await;
        let events = fixture.window("w");
        session.close(CloseCause::User).await;
        session.close(CloseCause::User).await;
        assert_eq!(events.exits().len(), 1);
        assert!(fixture.registry.session("t").is_none());
        let sent = events.all().len();
        session.write("echo no\n".into()).await.unwrap();
        sleep(Duration::from_millis(100)).await;
        assert_eq!(events.all().len(), sent);
    }

    #[tokio::test]
    async fn a_close_does_not_hang_on_a_write_the_child_never_reads() {
        let fixture = fixture(Timings::default());
        let command = "stty raw -echo; echo ready; exec sleep 60";
        let pty = pty(&fixture, Timings::default(), "bash", command);
        let session = fixture.run("t", "w", pty, Kind::Shell).await;
        fixture.window("w").until("ready").await;
        let writer = {
            let session = session.clone();
            tokio::spawn(async move { session.write(vec![b'x'; 8 << 20].into()).await })
        };
        sleep(Duration::from_millis(300)).await;
        assert!(!writer.is_finished(), "the write did not wait");
        let closed = timeout(Duration::from_secs(5), session.close(CloseCause::User));
        closed.await.expect("close hung");
        timeout(LIMIT, writer).await.unwrap().unwrap().unwrap();
        assert!(fixture.registry.session("t").is_none());
    }

    #[cfg(target_os = "linux")]
    mod jobs {
        use rustix::process::{Pid, Signal, kill_process};

        use super::*;
        use crate::common::until;

        /// The command name and state letter of `pid`.
        fn stat(pid: i32) -> Option<(String, char)> {
            let line = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let (open, end) = (line.find('(')?, line.rfind(')')?);
            let state = line[end + 1..].trim_start().chars().next()?;
            Some((line[open + 1..end].to_owned(), state))
        }

        fn alive(pid: i32) -> bool {
            stat(pid).is_some_and(|(_, state)| state != 'Z' && state != 'X')
        }

        /// Types `line`, which leaves a `sleep` job, and gives the job's pid.
        async fn job(fixture: &Fixture, id: &str, line: &str) -> i32 {
            type_in(fixture, id, &format!("{line}\necho started-$!")).await;
            let events = fixture.window("w");
            // The terminal echoes the typed line first.
            let pid = || {
                let text = events.text();
                let (_, rest) = text.rsplit_once("started-")?;
                rest.split_once(['\r', '\n'])?.0.trim().parse::<i32>().ok()
            };
            until(|| pid().is_some_and(|pid| stat(pid).is_some_and(|(name, _)| name == "sleep")))
                .await;
            pid().unwrap()
        }

        struct Reap(i32);

        impl Drop for Reap {
            fn drop(&mut self) {
                if let Some(pid) = Pid::from_raw(self.0) {
                    // It may be gone already.
                    kill_process(pid, Signal::KILL).ok();
                }
            }
        }

        /// bash and zsh hang up their jobs; each job has a group of its own.
        #[tokio::test]
        async fn a_close_ends_the_shell_and_the_jobs_it_hangs_up() {
            for name in ["bash", "zsh"] {
                if !installed(name) {
                    continue;
                }
                let fixture = fixture(Timings::default());
                let session = shell_in(&fixture, Timings::default(), name).await;
                let child = job(&fixture, "t", "sleep 300 &").await;
                let _reap = Reap(child);
                let shell = session.pid().unwrap().as_raw_nonzero().get();
                session.close(CloseCause::User).await;
                assert!(fixture.registry.session("t").is_none(), "{name}");
                until(|| !alive(shell) && !alive(child)).await;
            }
        }

        #[tokio::test]
        async fn a_job_the_shell_does_not_hang_up_lives_on_and_stalls_no_close() {
            let cases = [
                ("dash", "sleep 300 &"),
                ("bash", "sleep 300 & disown"),
                ("bash", "nohup sleep 300 >/dev/null 2>&1 &"),
                ("zsh", "sleep 300 & disown"),
            ];
            for (name, line) in cases {
                if !installed(name) {
                    continue;
                }
                // A stalled close takes all of it, so half of it tells a stall from load.
                let timings = Timings {
                    grace: Duration::from_secs(10),
                    ..Timings::default()
                };
                let fixture = fixture(timings);
                let session = shell_in(&fixture, timings, name).await;
                let child = job(&fixture, "t", line).await;
                let _reap = Reap(child);
                let closed = timeout(timings.grace / 2, session.close(CloseCause::User));
                closed.await.expect("close stalled");
                assert!(fixture.registry.session("t").is_none(), "{name}: {line}");
                sleep(Duration::from_millis(300)).await;
                assert!(alive(child), "{name}: {line}");
            }
        }

        #[tokio::test]
        async fn a_terminal_ends_when_its_shell_exits_and_leaves_a_job() {
            let fixture = fixture(Timings::default());
            shell_in(&fixture, Timings::default(), "bash").await;
            let child = job(&fixture, "t", "sleep 300 & disown").await;
            let _reap = Reap(child);
            type_in(&fixture, "t", "exit").await;
            let ended = until(|| fixture.registry.session("t").is_none());
            timeout(Timings::default().grace, ended).await.unwrap();
            assert_eq!(fixture.window("w").exits(), [0]);
            assert!(alive(child));
        }
    }
}
