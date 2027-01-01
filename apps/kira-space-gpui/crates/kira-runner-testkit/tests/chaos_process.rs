//! kill -9 of the daemon, of an agent and of a desktop process. Every pid signalled here was read
//! from the case's own state folder or is a child the case started.

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/daemon.rs"]
mod daemon;
#[cfg(test)]
#[path = "common/link.rs"]
mod link;
#[cfg(test)]
#[path = "common/client.rs"]
mod running;

#[cfg(test)]
mod cases {
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::time::Duration;

    use kira_runner_journal::Kind;
    use kira_runner_testkit::client::{MemStore, client, hooks, pipe_spec, unix, wait_for};
    use kira_runner_testkit::hooks::body;
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::proc::{Proc, child_pgid, kill_group, no_stray_groups, pgids};
    use kira_runner_testkit::program::Kind as Program;
    use kira_runner_testkit::scenario::{
        Driven, Hold, LIMIT, finished, info, line_script, peer_options, post_hooks,
        subsequence_miss,
    };
    use kira_runner_testkit::seeds;
    use tokio::time::sleep;

    use super::common::case;
    use super::running::run;
    use super::{daemon, link};

    const SIGKILL: i64 = 9;

    /// kill -9 of the daemon in the middle of a stream. The next redial starts a daemon that
    /// reloads the journals, ends the orphaned agent as lost and kills its group. The view stays
    /// dense, every acknowledged hook still arrives once and in order, and no agent survives.
    #[test]
    fn chaos_kill_daemon() {
        case(async {
            seeds::each("chaos_kill_daemon", 6, async |_, mut rng| {
                let home = tempfile::tempdir().expect("home");
                let daemon = Proc::new(home.path(), Program::Released).await.unwrap();
                let c = run(client(
                    Arc::new(daemon.transport()),
                    Arc::new(MemStore::default()),
                    |_| {},
                ));
                c.start(pipe_spec("s1", &line_script(600))).await.unwrap();
                let ledger = Arc::new(Ledger::default());
                let session = c.open("s1", ledger.clone()).await.unwrap();
                let posts = hooks(c.wait().await.unwrap()).await.unwrap();
                let posting = async {
                    let mut i = 0;
                    // Ends with the daemon.
                    while posts.post("s1", &body("s1", i)).await.is_ok() {
                        i += 1;
                        sleep(Duration::from_millis(3)).await;
                    }
                };
                let killing = async {
                    let after = 5 + rng.usize(0..40);
                    wait_for(LIMIT, "output", || ledger.count() >= after)
                        .await
                        .unwrap();
                    let groups = pgids(&daemon.state);
                    assert_eq!(groups.len(), 1, "agent groups {groups:?}");
                    daemon.kill().await.unwrap();
                    groups
                };
                let ((), groups) = tokio::join!(posting, killing);
                finished(&session, LIMIT).await.unwrap();
                assert!(session.error().is_none(), "{:?}", session.error());
                ledger.check(true).unwrap();
                let exits = ledger.exits();
                assert!(matches!(exits.as_slice(), [exit] if exit.lost), "{exits:?}");
                let acked: Vec<Vec<u8>> = posts
                    .acked("s1")
                    .into_iter()
                    .map(String::into_bytes)
                    .collect();
                let applied = ledger.texts(Kind::Hook);
                assert_eq!(
                    subsequence_miss(&acked, &applied),
                    None,
                    "an acknowledged hook is missing after the restart"
                );
                no_stray_groups(&groups).await.unwrap();
                drop(posts);
                c.close().await;
            })
            .await
            .unwrap();
        });
    }

    /// kill -9 of one agent's process group: its session ends once with the signal, a neighbour is
    /// untouched, and nothing is left in the killed group.
    #[test]
    fn chaos_kill_agent() {
        case(async {
            seeds::each("chaos_kill_agent", 8, async |_, mut rng| {
                let dir = tempfile::tempdir().expect("dir");
                let daemon = daemon::start(dir.path(), peer_options()).await;
                let c = run(client(
                    Arc::new(unix(dir.path())),
                    Arc::new(MemStore::default()),
                    |_| {},
                ));
                let hold = Hold::new(dir.path(), "bystander");
                c.start(pipe_spec("victim", &line_script(60)))
                    .await
                    .unwrap();
                c.start(pipe_spec("bystander", &hold.after(&line_script(60))))
                    .await
                    .unwrap();
                let victim = Arc::new(Ledger::default());
                let first = c.open("victim", victim.clone()).await.unwrap();
                let bystander = Arc::new(Ledger::default());
                let second = c.open("bystander", bystander.clone()).await.unwrap();
                let clean = link::open(dir.path()).await;
                let posts = hooks((*clean).clone()).await.unwrap();
                let (posted, pgid) =
                    tokio::join!(post_hooks(&posts, "bystander", 10, true), async {
                        let after = 3 + rng.usize(0..30);
                        wait_for(LIMIT, "victim output", || victim.count() >= after)
                            .await
                            .unwrap();
                        let pgid = child_pgid(dir.path(), "victim").expect("victim pid");
                        kill_group(pgid);
                        pgid
                    });
                hold.release().unwrap();
                finished(&first, LIMIT).await.unwrap();
                finished(&second, LIMIT).await.unwrap();
                posted.unwrap();
                let exits = victim.exits();
                assert!(
                    matches!(exits.as_slice(), [exit] if exit.signal == SIGKILL),
                    "{exits:?}"
                );
                victim.check(true).unwrap();
                let driven = Driven {
                    ledger: bystander,
                    session: second,
                };
                driven.verify(&posts, 60).unwrap();
                no_stray_groups(&[pgid]).await.unwrap();
                drop(posts);
                c.close().await;
                clean.close().await;
                daemon.close().await;
            })
            .await
            .unwrap();
        });
    }

    fn helper(state: &Path, dir: &Path) -> Command {
        // Set by cargo for the tests of this package.
        let program = std::env::var_os("CARGO_BIN_EXE_runner-suite-helper")
            .expect("cargo test sets the helper's path");
        let mut command = Command::new(program);
        command
            .arg("helper-client")
            .arg("--state")
            .arg(state)
            .arg("--store")
            .arg(dir.join("store.json"))
            .arg("--applied")
            .arg(dir.join("applied"))
            .arg("--session")
            .arg("s1")
            .stdin(Stdio::null());
        command
    }

    /// `seqs` is `1..=last` with at most `repeats` repeats of a seq right after itself.
    fn seq_run(seqs: &[u64], last: u64, repeats: usize) -> Result<(), String> {
        let mut seen = 0;
        let mut next = 1;
        for &seq in seqs {
            if seq == next {
                next += 1;
            } else if seq + 1 == next {
                seen += 1;
            } else {
                return Err(format!("applied seq {seq} where {next} was due"));
            }
        }
        if next - 1 != last {
            return Err(format!(
                "applied through seq {}, journal has {last}",
                next - 1
            ));
        }
        if seen > repeats {
            return Err(format!("{seen} repeated seqs after {repeats} kills"));
        }
        Ok(())
    }

    /// kill -9 of the desktop process, over and over, while a session streams. The client stores
    /// each seq after applying it, so a kill repeats at most the record in flight; no seq is
    /// skipped and the exit arrives.
    #[test]
    fn chaos_kill_client() {
        case(async {
            seeds::each("chaos_kill_client", 4, async |_, mut rng| {
                const KILLS: usize = 3;
                let dir = tempfile::tempdir().expect("dir");
                let daemon = daemon::start(dir.path(), peer_options()).await;
                let c = run(client(
                    Arc::new(unix(dir.path())),
                    Arc::new(MemStore::default()),
                    |_| {},
                ));
                c.start(pipe_spec("s1", &line_script(400))).await.unwrap();
                // The agent keeps running.
                c.close().await;
                let files = tempfile::tempdir().expect("files");
                for _ in 0..KILLS {
                    let mut child = helper(dir.path(), files.path()).spawn().unwrap();
                    sleep(Duration::from_millis(rng.u64(40..120))).await;
                    child.kill().unwrap();
                    child.wait().unwrap();
                }
                let mut last_run = helper(dir.path(), files.path());
                let out = tokio::task::spawn_blocking(move || last_run.output())
                    .await
                    .unwrap()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "final helper client: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
                let applied = std::fs::read_to_string(files.path().join("applied")).unwrap();
                // A kill can cut the last line short.
                let seqs: Vec<u64> = applied.lines().filter_map(|l| l.parse().ok()).collect();
                let clean = link::open(dir.path()).await;
                let last = info(&clean, "s1").await.unwrap().last_seq;
                seq_run(&seqs, last, KILLS).unwrap();
                clean.close().await;
                daemon.close().await;
            })
            .await
            .unwrap();
        });
    }
}
