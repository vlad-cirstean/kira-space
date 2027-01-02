//! Ids, windows, moves and change notices, over a backend the test drives.

#[cfg(test)]
mod common;

#[cfg(test)]
mod cases {
    use std::io;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use bytes::Bytes;
    use futures_util::future::BoxFuture;
    use kira_svc_terminal::args::Kind;
    use kira_svc_terminal::backend::{Backend, CloseCause, Exit, OnData, Size, Timings};
    use kira_svc_terminal::registry::OpenError;
    use rustix::process::Pid;
    use tokio::sync::mpsc;
    use tokio::time::timeout;

    use super::common::{LIMIT, fixture, open, until};

    enum Step {
        Output(Bytes),
        Exit(i64),
    }

    /// A child that does what it is told, and ends when stopped.
    struct Fake {
        steps: mpsc::UnboundedSender<Step>,
        taken: Mutex<Option<mpsc::UnboundedReceiver<Step>>>,
        stopped: Mutex<Vec<CloseCause>>,
    }

    impl Fake {
        fn new() -> Arc<Self> {
            let (steps, taken) = mpsc::unbounded_channel();
            Arc::new(Self {
                steps,
                taken: Mutex::new(Some(taken)),
                stopped: Mutex::default(),
            })
        }

        fn output(&self, text: &'static str) {
            self.steps.send(Step::Output(text.into())).ok();
        }

        fn exit(&self, code: i64) {
            self.steps.send(Step::Exit(code)).ok();
        }
    }

    impl Backend for Fake {
        fn pid(&self) -> Option<Pid> {
            None
        }

        fn write(&self, _: Bytes) -> BoxFuture<'_, io::Result<()>> {
            Box::pin(std::future::ready(Ok(())))
        }

        fn resize(&self, _: Size) -> BoxFuture<'_, io::Result<()>> {
            Box::pin(std::future::ready(Ok(())))
        }

        fn folder(&self) -> BoxFuture<'_, Option<PathBuf>> {
            Box::pin(std::future::ready(None))
        }

        fn pump(&self, mut on_data: OnData) -> BoxFuture<'static, Exit> {
            let mut steps = self.taken.lock().unwrap().take().unwrap();
            Box::pin(async move {
                let code = loop {
                    match steps.recv().await {
                        Some(Step::Output(data)) => on_data(data),
                        Some(Step::Exit(code)) => break code,
                        None => break -1,
                    }
                };
                Exit::Code {
                    code,
                    error: String::new(),
                }
            })
        }

        fn stop(&self, cause: CloseCause) -> BoxFuture<'_, ()> {
            self.stopped.lock().unwrap().push(cause);
            self.exit(-1);
            Box::pin(std::future::ready(()))
        }
    }

    #[tokio::test]
    async fn a_taken_id_is_refused_until_its_terminal_ended() {
        let fixture = fixture(Timings::default());
        let reserved = fixture.registry.reserve("t", "w").unwrap();
        let taken = fixture.registry.reserve("t", "w").err();
        assert_eq!(taken, Some(OpenError::Duplicate));
        drop(reserved);
        let fake = Fake::new();
        fixture.run("t", "w", fake.clone(), Kind::Shell).await;
        let taken = fixture.registry.reserve("t", "w").err();
        assert_eq!(taken, Some(OpenError::Duplicate));
        fake.exit(0);
        until(|| fixture.registry.reserve("t", "w").is_ok()).await;
    }

    #[tokio::test]
    async fn a_window_or_registry_that_closed_during_an_open_gets_no_terminal() {
        let fixture = fixture(Timings::default());
        let reserved = fixture.registry.reserve("late", "w").unwrap();
        let after = fixture.registry.reserve("after", "w2").unwrap();
        // Decided at the call, not at the first poll.
        let closed = fixture.registry.close_window("w");
        let fake = Fake::new();
        let late = open(&reserved, Kind::Agent, fixture.home.path(), Duration::ZERO);
        let refused = timeout(LIMIT, reserved.start(fake.clone(), late)).await;
        assert_eq!(refused.unwrap().err(), Some(OpenError::Closed));
        assert_eq!(*fake.stopped.lock().unwrap(), [CloseCause::Window]);
        assert_eq!(fixture.window("w").exits(), [-1]);
        assert!(fixture.registry.session("late").is_none());
        assert!(fixture.registry.agents().is_empty());
        closed.await;

        fixture.registry.close_all().await;
        let fake = Fake::new();
        let late = open(&after, Kind::Shell, fixture.home.path(), Duration::ZERO);
        let refused = timeout(LIMIT, after.start(fake.clone(), late)).await;
        assert_eq!(refused.unwrap().err(), Some(OpenError::Closed));
        assert_eq!(*fake.stopped.lock().unwrap(), [CloseCause::Quit]);
        let next = fixture.registry.reserve("next", "w3").err();
        assert_eq!(next, Some(OpenError::Closed));
    }

    #[tokio::test]
    async fn closing_a_window_leaves_the_others_alive() {
        let fixture = fixture(Timings::default());
        let (a, b) = (Fake::new(), Fake::new());
        fixture.run("a", "wa", a.clone(), Kind::Shell).await;
        fixture.run("b", "wb", b.clone(), Kind::Shell).await;
        let closing = fixture.registry.close_window("wa");
        assert_eq!(fixture.registry.window_of("a"), None);
        closing.await;
        assert_eq!(fixture.window("wa").exits(), [-1]);
        assert!(fixture.registry.session("a").is_none());
        assert!(b.stopped.lock().unwrap().is_empty());
        b.output("alive");
        fixture.window("wb").until("alive").await;
    }

    #[tokio::test]
    async fn change_notices_coalesce_and_block_no_open() {
        let fixture = fixture(Timings::default());
        let changes = fixture.registry.changes();
        let seen = Arc::new(AtomicUsize::new(0));
        let mut reader = changes.clone();
        for n in 0..10 {
            let id = format!("s{n}");
            fixture.run(&id, "w", Fake::new(), Kind::Agent).await;
        }
        assert!(reader.has_changed().unwrap());
        reader.changed().await.unwrap();
        seen.fetch_add(1, Ordering::SeqCst);
        assert!(!reader.has_changed().unwrap());
        assert_eq!(fixture.registry.agents().len(), 10);
        fixture.registry.close_all().await;
        assert!(reader.has_changed().unwrap());
        assert!(fixture.registry.agents().is_empty());
    }

    #[tokio::test]
    async fn a_terminal_that_ended_while_held_gives_output_and_exit_to_its_adopter_once() {
        let fixture = fixture(Timings::default());
        let fake = Fake::new();
        fixture.run("t", "a", fake.clone(), Kind::Agent).await;
        fake.output("one ");
        fixture.window("a").until("one ").await;
        assert_eq!(fixture.registry.hold("t").unwrap().end, 4);
        fake.output("two");
        fake.exit(3);
        until(|| fixture.registry.session("t").is_none()).await;
        assert!(fixture.registry.reown("t", "a", "b"));
        let adopted = fixture.registry.adopt("t", "b").unwrap();
        assert_eq!((adopted.data.as_str(), adopted.end), ("dHdv", 7));
        assert_eq!((adopted.exited, adopted.exit_code), (true, Some(3)));
        assert!(fixture.window("b").all().is_empty());
        assert_eq!(fixture.window("a").all().len(), 1);
        assert!(!fixture.registry.hold("t").unwrap().live);
        assert!(fixture.registry.adopt("t", "b").is_err());
    }

    /// Both take the terminal's output lock, so the held bytes never follow a later batch.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_release_never_swaps_with_the_next_batch() {
        let fixture = fixture(Timings::default());
        let reserved = fixture.registry.reserve("t", "w").unwrap();
        let outlet = reserved.outlet();
        let (_session, _end) = fixture
            .start(reserved, Fake::new(), Kind::Shell, Duration::ZERO)
            .await;
        let registry = fixture.registry.clone();
        let producer = std::thread::spawn(move || {
            for n in 0..20_000u32 {
                outlet.send(format!("<{n}>").into(), None);
            }
        });
        while !producer.is_finished() {
            registry.hold("t").unwrap();
            std::thread::yield_now();
            registry.release("t");
        }
        producer.join().unwrap();
        let sent = fixture.window("w").all();
        let want: String = (0..20_000u32).map(|n| format!("<{n}>")).collect();
        assert_eq!(fixture.window("w").text(), want);
        let mut end = 0;
        for delivery in sent {
            end += delivery.data.len() as i64;
            assert_eq!(delivery.end, end);
        }
    }
}
