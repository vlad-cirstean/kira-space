//! Ops the host asks the desktop to run, queued while it is away.

mod common;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod linked;
#[cfg(test)]
mod restart;

#[cfg(test)]
mod cases {
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use kira_base::sync::lock;
    use kira_runner_client::{Error, drive};
    use kira_runner_proto::message::{self, Message, OP_FAILED, OP_OK, OP_PUSH, OpInfo, RoutedOp};
    use kira_runner_proto::transport::Transport;
    use kira_runner_proto::write_frame;
    use kira_runner_testkit::client::{MemStore, client, unix};
    use kira_runner_testkit::proc::Proc;
    use kira_runner_testkit::program::{Kind, Peer, PeerOptions};
    use tempfile::TempDir;

    use crate::common::{Running, run};
    use crate::harness::test;
    use crate::linked::linked;
    use crate::restart::{exit, until};

    /// A scripted desktop: records each routed op and answers it, or hangs up on the first `drop`
    /// of them the way a lost link does. With `hang` the first op is never answered.
    #[derive(Default)]
    struct Script {
        seen: Mutex<Vec<RoutedOp>>,
        drop: AtomicUsize,
        hang: bool,
    }

    impl Script {
        fn ids(&self) -> Vec<u64> {
            lock(&self.seen).iter().map(|op| op.op_id).collect()
        }
    }

    async fn desktop(transport: Arc<dyn Transport>, script: Arc<Script>) -> Running {
        let store = Arc::new(MemStore::default());
        let client = run(client(transport, store, |config| {
            config.options.on_peer_stream = Some(Arc::new(move |first, mut stream, cancel| {
                let script = script.clone();
                Box::pin(async move {
                    let Message::RoutedOp(op) = first else {
                        return;
                    };
                    let (id, line) = (op.op_id, format!("step {} {}", op.op, op.branch));
                    let code = i64::from(op.branch == "bad");
                    let first_seen = {
                        let mut seen = lock(&script.seen);
                        seen.push(op);
                        seen.len() == 1
                    };
                    let dropped =
                        script
                            .drop
                            .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                                left.checked_sub(1)
                            });
                    if dropped.is_ok() {
                        return;
                    }
                    if script.hang && first_seen {
                        cancel.cancelled().await;
                        return;
                    }
                    let step = message::OpStep {
                        line,
                        ..message::OpStep::default()
                    };
                    write_frame(&mut stream, &step.into()).await.ok();
                    let done = message::OpDone {
                        op_id: id,
                        code,
                        ..message::OpDone::default()
                    };
                    write_frame(&mut stream, &done.into()).await.ok();
                })
            }));
        }));
        client.wait().await.expect("link");
        client
    }

    fn routed(branch: &str) -> RoutedOp {
        RoutedOp {
            op: OP_PUSH.to_owned(),
            repo: "r1".to_owned(),
            dir: format!("/kira/work/wt/r1/{branch}"),
            git_dir: "/kira/work/repos/r1.git".to_owned(),
            branch: branch.to_owned(),
            runner: "/opt/kira/bin/kira-runner".to_owned(),
            ..RoutedOp::default()
        }
    }

    /// Asks like a `kira-git` process: a link of its own per op.
    async fn ask(
        transport: &dyn Transport,
        op: RoutedOp,
    ) -> (Result<message::OpDone, Error>, Vec<String>) {
        linked(transport, "kira-git", async |conn| {
            let mut lines = Vec::new();
            let done = conn.routed_op(op, |line| lines.push(line.to_owned())).await;
            (done, lines)
        })
        .await
    }

    async fn status(transport: &dyn Transport) -> Vec<OpInfo> {
        linked(transport, "kira-git", async |conn| {
            conn.op_status().await.expect("status")
        })
        .await
    }

    async fn daemon(home: &Path) -> Proc {
        Proc::new(home, Kind::Released).await.expect("daemon")
    }

    fn temp() -> TempDir {
        tempfile::tempdir().expect("temp dir")
    }

    #[test]
    fn routed_op_live() {
        test(async || {
            let temp = temp();
            let proc = daemon(temp.path()).await;
            let link = &proc.transport();
            let script = Arc::new(Script::default());
            let client = desktop(Arc::new(proc.transport()), script.clone()).await;
            until("the desktop to register", async || {
                ask(link, routed("probe")).await.0.is_ok() && !script.ids().is_empty()
            })
            .await;
            let (done, lines) = ask(link, routed("bad")).await;
            let done = done.expect("op");
            assert!(!done.queued && done.code == 1, "{done:?}");
            assert_eq!(lines, ["step push bad"]);
            let ops = status(link).await;
            let last = ops.last().expect("an op");
            assert!(last.state == OP_FAILED && last.code == 1, "{ops:?}");
            assert_eq!(last.lines, lines);
            client.close().await;
        });
    }

    #[test]
    fn routed_op_queue_survives_restart_and_runs_in_order() {
        test(async || {
            let temp = temp();
            let proc = daemon(temp.path()).await;
            let link = &proc.transport();
            for id in 1..=3 {
                let (done, _) = ask(link, routed(&format!("b{id}"))).await;
                let done = done.expect("op");
                assert!(done.queued && done.op_id == id, "{done:?}");
            }
            // The daemon exits while the desktop is away; the queue is on disk.
            exit(&proc).await;
            let script = Arc::new(Script::default());
            let client = desktop(Arc::new(proc.transport()), script.clone()).await;
            until("the queued ops to reach the desktop", async || {
                script.ids().len() == 3
            })
            .await;
            assert_eq!(script.ids(), [1, 2, 3]);
            let first = lock(&script.seen)[0].clone();
            assert!(first.replayed && first.queued_ms != 0, "{first:?}");
            until("every op to finish", async || {
                let ops = status(link).await;
                ops.len() == 3 && ops[2].state == OP_OK
            })
            .await;
            client.close().await;
        });
    }

    #[test]
    fn routed_op_requeued_when_the_link_breaks() {
        test(async || {
            let temp = temp();
            let proc = daemon(temp.path()).await;
            let link = &proc.transport();
            let script = Arc::new(Script {
                drop: AtomicUsize::new(1),
                ..Script::default()
            });
            let client = desktop(Arc::new(proc.transport()), script).await;
            until("the desktop to register", async || {
                let (done, _) = ask(link, routed("x")).await;
                done.is_ok_and(|done| done.queued || done.code == 0)
            })
            .await;
            // The first op was hung up on: it is queued again, and the next op pushes both
            // through, oldest first.
            let (done, _) = ask(link, routed("y")).await;
            let done = done.expect("second op");
            assert!(!done.queued && done.code == 0, "{done:?}");
            let ops = status(link).await;
            assert!(ops.iter().all(|op| op.state == OP_OK), "{ops:?}");
            client.close().await;
        });
    }

    type Change = fn(&mut RoutedOp);

    #[test]
    fn routed_op_refusals() {
        test(async || {
            let temp = temp();
            let proc = daemon(temp.path()).await;
            let link = &proc.transport();
            let changes: [(&str, Change); 6] = [
                ("unknown op", |op| op.op = "force-push".to_owned()),
                ("dotted repo", |op| op.repo = "../x".to_owned()),
                ("relative dir", |op| op.dir = "wt/x".to_owned()),
                ("space runner", |op| op.runner = "/opt/my runner".to_owned()),
                ("flag branch", |op| op.branch = "-f".to_owned()),
                ("push no branch", |op| op.branch = String::new()),
            ];
            for (what, change) in changes {
                let mut op = routed("b");
                change(&mut op);
                let (done, _) = ask(link, op).await;
                assert!(done.is_err(), "{what}: refusal expected, got {done:?}");
            }
            let ops = status(link).await;
            assert!(ops.is_empty(), "a refused op was queued: {ops:?}");
        });
    }

    /// A desktop that never answers fails the op at the timeout instead of queueing it again, and
    /// the next op runs.
    #[test]
    fn routed_op_timeout_fails_and_unblocks_queue() {
        test(async || {
            let temp = temp();
            let state = temp.path().join("state");
            let options = PeerOptions {
                op_timeout_ms: 300,
                ..PeerOptions::default()
            };
            let (peer, driver) = Peer::start(&state, options).await.expect("daemon");
            drive(driver, async {
                let link = &unix(&state);
                let script = Arc::new(Script {
                    hang: true,
                    ..Script::default()
                });
                let client = desktop(Arc::new(unix(&state)), script.clone()).await;
                for branch in ["a", "b"] {
                    ask(link, routed(branch)).await.0.expect("op");
                }
                until("the first op to fail and the second to run", async || {
                    let ops = status(link).await;
                    ops.len() == 2 && ops[0].state == OP_FAILED && ops[1].state == OP_OK
                })
                .await;
                assert!(script.ids().len() >= 2, "{:?}", script.ids());
                client.close().await;
                peer.close().await.expect("daemon closed");
            })
            .await;
        });
    }
}
