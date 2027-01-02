//! Routing and its wording, the stop, and what one failure leaves running.

#[cfg(test)]
mod cases {
    use std::pin::pin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use futures_util::future::{Either, select};
    use kira_backend::fake::{Fake, FakeHost};
    use kira_backend::message::{Event, Events, StreamName};
    use kira_backend::{Backend, CallError, HostCalls, Stream, StreamError, codes, stream_limit};
    use kira_service::{
        BoxFuture, BuildError, Config, Ctx, NOT_PORTED, Registry, ServerStream, Service,
        ServiceError, Upstream, start,
    };
    use kira_wire::hostcall::{CloseAnswer, WindowState};
    use kira_wire::{Channel, Json, Method};
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    use jiff as _;
    use serde_ignored as _;
    use serde_path_to_error as _;
    use tokio_util as _;
    use tracing as _;
    use tracing_subscriber as _;

    #[derive(Serialize, Deserialize)]
    struct Text {
        text: String,
        #[serde(default)]
        inner: Option<Box<Text>>,
    }

    const ECHO: Method<(Text,), Text> = Method::new("Probe.Echo");
    const PANIC: Method<[(); 0], ()> = Method::new("Probe.Panic");
    const TASK: Method<[(); 0], ()> = Method::new("Probe.PanicTask");
    const ASK: Method<[(); 0], String> = Method::new("Probe.Ask");
    const NOTE: Channel<String> = Channel::new("kira:probe:note");

    struct Probe;

    impl Service for Probe {
        fn name(&self) -> &'static str {
            "Probe"
        }

        fn register(self: Arc<Self>, to: &mut Registry) {
            to.method(
                ECHO,
                |_: Arc<Self>, ctx: Ctx, (text,): (Text,)| async move {
                    ctx.events().emit(NOTE, text.text.clone());
                    Ok(text)
                },
            );
            to.method(PANIC, |_: Arc<Self>, _, _| async move {
                if true {
                    panic!("boom");
                }
                Ok(())
            });
            to.method(TASK, |_: Arc<Self>, ctx: Ctx, _| async move {
                ctx.spawn("probe task", async { panic!("in a task") });
                Ok(())
            });
            to.method(ASK, |_: Arc<Self>, ctx: Ctx, _| async move {
                let text = ctx
                    .host()
                    .call("clipboard.text", |host| {
                        host.clipboard_text(Default::default())
                    })
                    .await?;
                Ok(text.text)
            });
        }
    }

    struct DoorTaker;

    impl Service for DoorTaker {
        fn name(&self) -> &'static str {
            "DoorTaker"
        }

        fn register(self: Arc<Self>, to: &mut Registry) {
            const GET: Method<[(); 0], ()> = Method::new("DoorSecret.Get");
            to.method(GET, |_: Arc<Self>, _, _| async { Ok(()) });
        }
    }

    fn config(services: Vec<Arc<dyn Service>>) -> Config {
        Config {
            services,
            // A door group listed as data is still never relayed.
            data: &["Data", "DoorSecret"],
            known: &["Data.Get", "Later.Do"],
            grace: Duration::from_millis(500),
            ..Config::default()
        }
    }

    fn probe() -> Arc<dyn Backend> {
        start(config(vec![Arc::new(Probe)])).unwrap()
    }

    fn failure(backend: &Arc<dyn Backend>, method: &str, args: Json) -> (String, String) {
        match backend.call_raw(method, args).wait_blocking() {
            Err(CallError::Remote(error)) => (error.code, error.message),
            other => panic!("{method}: {other:?}"),
        }
    }

    #[test]
    fn routing_and_wording() {
        let backend = probe();
        let cases = [
            (
                "Nope.Do",
                json!([]),
                codes::UNKNOWN_METHOD,
                "unknown method Nope.Do",
            ),
            (
                "Later.Do",
                json!([]),
                NOT_PORTED,
                "Later.Do is not ported yet",
            ),
            (
                "door.ask",
                json!([]),
                codes::UNKNOWN_METHOD,
                "unknown method door.ask",
            ),
            (
                "Data.DoorOpen",
                json!([]),
                codes::UNKNOWN_METHOD,
                "unknown method Data.DoorOpen",
            ),
            (
                "DoorSecret.Get",
                json!([]),
                codes::UNKNOWN_METHOD,
                "unknown method DoorSecret.Get",
            ),
            (
                "Data.Get",
                json!([]),
                codes::UNAVAILABLE,
                "Data.Get: there is no data program",
            ),
            (
                "Probe.Echo",
                json!([]),
                codes::BAD_REQUEST,
                "Probe.Echo expects 1 arguments, got 0",
            ),
            (
                "Probe.Echo",
                json!({}),
                codes::BAD_REQUEST,
                "Probe.Echo: args is not an array",
            ),
            (
                "Probe.Echo",
                json!([{"text": "a", "inner": {"text": "b", "extra": "secret"}}]),
                codes::BAD_REQUEST,
                "Probe.Echo: could not parse argument #0: json: unknown field \"extra\"",
            ),
            (
                "Probe.Echo",
                json!([{"text": "a", "inner": {"text": 7}}]),
                codes::BAD_REQUEST,
                "Probe.Echo: could not parse argument #0: wrong type for field \"inner.text\"",
            ),
            (
                "Probe.Echo",
                json!(["secret"]),
                codes::BAD_REQUEST,
                "Probe.Echo: could not parse argument #0: invalid value",
            ),
            (
                "Probe.Panic",
                json!([]),
                codes::INTERNAL,
                "Probe.Panic: panic: boom",
            ),
        ];
        for (method, args, code, message) in cases {
            assert_eq!(
                failure(&backend, method, args),
                (code.into(), message.into())
            );
        }
        // The panic ended one call only.
        backend.call(TASK, []).wait_blocking().unwrap();
        let echoed = backend.call_raw("Probe.Echo", json!([{"text": "still here"}]));
        assert_eq!(echoed.wait_blocking().unwrap()["text"], "still here");
        assert_eq!(backend.events().try_recv().unwrap().payload, "still here");
    }

    #[test]
    fn a_name_has_one_server() {
        let twice = start(config(vec![Arc::new(Probe), Arc::new(Probe)]));
        assert_eq!(twice.err(), Some(BuildError::Twice("Probe.Echo".into())));
        let mut taken = config(vec![Arc::new(Probe)]);
        taken.data = &["Probe"];
        assert_eq!(
            start(taken).err(),
            Some(BuildError::DataService("Probe.Echo".into()))
        );
        let door = start(config(vec![Arc::new(DoorTaker)]));
        assert_eq!(door.err(), Some(BuildError::Door("DoorSecret.Get".into())));
    }

    #[derive(Clone, Copy)]
    enum How {
        Stops,
        Hangs,
        Panics,
        NeverStarts,
        Fails,
    }

    struct Part {
        name: &'static str,
        how: How,
        stopped: Arc<Mutex<Vec<&'static str>>>,
    }

    impl Service for Part {
        fn name(&self) -> &'static str {
            self.name
        }

        fn register(self: Arc<Self>, _: &mut Registry) {}

        fn start(self: Arc<Self>, _: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
            Box::pin(async move {
                match self.how {
                    How::NeverStarts => std::future::pending().await,
                    How::Fails => Err(ServiceError::new(codes::INTERNAL, "no disk")),
                    _ => Ok(()),
                }
            })
        }

        fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
            Box::pin(async move {
                self.stopped.lock().unwrap().push(self.name);
                match self.how {
                    How::Hangs => std::future::pending().await,
                    How::Panics => panic!("in stop"),
                    _ => {}
                }
            })
        }
    }

    fn parts(hows: &[(&'static str, How)]) -> (Arc<dyn Backend>, Arc<Mutex<Vec<&'static str>>>) {
        let stopped = Arc::new(Mutex::new(Vec::new()));
        let mut services: Vec<Arc<dyn Service>> = vec![Arc::new(Probe)];
        for &(name, how) in hows {
            services.push(Arc::new(Part {
                name,
                how,
                stopped: stopped.clone(),
            }));
        }
        (start(config(services)).unwrap(), stopped)
    }

    fn echo(backend: &Arc<dyn Backend>) -> kira_backend::Call<Text> {
        let text = Text {
            text: "x".into(),
            inner: None,
        };
        backend.call(ECHO, (text,))
    }

    #[test]
    fn stop_is_newest_first_and_passes_a_hang_and_a_panic() {
        let (backend, stopped) = parts(&[("A", How::Stops), ("B", How::Hangs), ("C", How::Panics)]);
        echo(&backend).wait_blocking().unwrap();
        backend.shutdown();
        backend.shutdown();
        assert_eq!(*stopped.lock().unwrap(), ["C", "B", "A"]);
        assert!(matches!(
            echo(&backend).wait_blocking(),
            Err(CallError::BackendGone(_))
        ));
    }

    #[test]
    fn stop_during_start_gives_up_the_waiting_step() {
        let (backend, stopped) = parts(&[("A", How::Stops), ("B", How::NeverStarts)]);
        let waiting = echo(&backend);
        // Until A has started.
        std::thread::sleep(Duration::from_millis(100));
        backend.shutdown();
        let Err(CallError::Remote(error)) = waiting.wait_blocking() else {
            panic!("a waiting call is refused");
        };
        assert_eq!(error.code, "E_CANCELLED");
        assert_eq!(error.message, "Probe.Echo: the backend is shutting down");
        assert_eq!(*stopped.lock().unwrap(), ["A"]);
    }

    #[test]
    fn a_stop_refuses_only_a_terminal_open_as_a_conflict() {
        let (backend, stopped) = parts(&[("A", How::Hangs)]);
        echo(&backend).wait_blocking().unwrap();
        let quitting = backend.clone();
        let quit = std::thread::spawn(move || quitting.shutdown());
        // A hanging stop holds the backend in the stopping phase.
        while stopped.lock().unwrap().is_empty() {
            std::thread::yield_now();
        }
        for (method, code) in [
            ("TerminalService.Open", codes::CONFLICT),
            ("Probe.Echo", codes::CANCELLED),
        ] {
            let message = format!("{method}: the backend is shutting down");
            assert_eq!(failure(&backend, method, json!([])), (code.into(), message));
        }
        quit.join().unwrap();
    }

    #[test]
    fn a_start_that_fails_ends_the_backend() {
        let (backend, stopped) = parts(&[("A", How::Stops), ("B", How::Fails)]);
        let Err(CallError::BackendGone(gone)) = echo(&backend).wait_blocking() else {
            panic!("a waiting call learns why");
        };
        assert_eq!(gone.reason, "B did not start: no disk");
        backend.shutdown();
        assert_eq!(*stopped.lock().unwrap(), ["A"]);
        assert!(backend.is_gone());
        assert!(backend.events().recv_blocking().is_err());
    }

    /// The app's window thread waits in `shutdown` while the host call waits for that thread.
    #[test]
    fn stop_does_not_wait_for_a_host_call() {
        let backend = probe();
        let host = Arc::new(FakeHost::default());
        let (entered, in_host) = mpsc::channel();
        let (_release, released) = mpsc::channel::<()>();
        let released = Mutex::new(released);
        host.on(kira_wire::hostcall::CLIPBOARD_TEXT, move |_| {
            entered.send(()).unwrap();
            released.lock().unwrap().recv().ok();
            Ok(Default::default())
        });
        backend.serve_host(host);
        let asked = backend.call(ASK, []);
        in_host.recv_timeout(Duration::from_secs(5)).unwrap();
        backend.shutdown();
        let Err(CallError::Remote(error)) = asked.wait_blocking() else {
            panic!("the call ends without the host's answer");
        };
        assert_eq!(error.code, codes::UNAVAILABLE);
    }

    #[test]
    fn quit_stops_and_then_tells_the_app() {
        let backend = probe();
        let host = Arc::new(FakeHost::default());
        backend.serve_host(host.clone());
        echo(&backend).wait_blocking().unwrap();
        backend.quit();
        // The event queue closes last, after app.exit.
        while backend.events().recv_blocking().is_ok() {}
        let made: Vec<String> = host.calls().into_iter().map(|call| call.method).collect();
        assert_eq!(made, ["app.exit"]);
        // The stop released the handle, and takes none from now on.
        // The thread that answered `app.exit` may still hold it.
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while Arc::strong_count(&host) > 1 && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(Arc::strong_count(&host), 1);
        backend.serve_host(host.clone());
        assert_eq!(Arc::strong_count(&host), 1);
    }

    /// Starts a task, then fails or never finishes its start.
    struct Starter {
        fails: bool,
        ended: Arc<AtomicBool>,
        stopped: Arc<AtomicBool>,
    }

    impl Service for Starter {
        fn name(&self) -> &'static str {
            "Starter"
        }

        fn register(self: Arc<Self>, _: &mut Registry) {}

        fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
            Box::pin(async move {
                let (ended, token) = (self.ended.clone(), ctx.clone());
                ctx.spawn("starter task", async move {
                    token.cancelled().await;
                    ended.store(true, Ordering::Relaxed);
                    Ok(())
                });
                if !self.fails {
                    std::future::pending::<()>().await;
                }
                Err(ServiceError::new(codes::INTERNAL, "no disk"))
            })
        }

        fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
            Box::pin(async move { self.stopped.store(true, Ordering::Relaxed) })
        }
    }

    #[test]
    fn a_start_without_success_cancels_the_service() {
        for fails in [true, false] {
            let (ended, stopped) = (Arc::default(), Arc::default());
            let starter = Starter {
                fails,
                ended: Arc::clone(&ended),
                stopped: Arc::clone(&stopped),
            };
            let backend = start(config(vec![Arc::new(starter)])).unwrap();
            // Until the task is spawned.
            std::thread::sleep(Duration::from_millis(100));
            backend.shutdown();
            assert!(
                ended.load(Ordering::Relaxed),
                "fails {fails}: the task was dropped"
            );
            assert!(!stopped.load(Ordering::Relaxed), "fails {fails}: stopped");
        }
    }

    /// A data program that hangs in its stop for all the time it is given.
    struct Hung {
        fake: Arc<Fake>,
        given: mpsc::Sender<Duration>,
        over: Arc<AtomicBool>,
    }

    impl Backend for Hung {
        fn call_raw(&self, method: &str, args: Json) -> kira_backend::Call<Json> {
            self.fake.call_raw(method, args)
        }

        fn events(&self) -> Events {
            self.fake.events()
        }

        fn open_stream(&self, name: StreamName) -> Result<Stream, CallError> {
            self.fake.open_stream(name)
        }

        fn serve_host(&self, calls: Arc<dyn HostCalls>) {
            self.fake.serve_host(calls);
        }

        fn report_window(&self, state: WindowState) {
            self.fake.report_window(state);
        }

        fn request_close(&self, key: &str) -> kira_backend::Call<CloseAnswer> {
            self.fake.request_close(key)
        }

        fn quit(&self) {
            self.fake.quit();
        }

        fn shutdown(&self) {
            self.shutdown_within(Duration::MAX);
        }

        fn shutdown_within(&self, grace: Duration) {
            self.given.send(grace).unwrap();
            std::thread::sleep(grace);
            self.over.store(true, Ordering::Relaxed);
        }
    }

    #[test]
    fn a_data_program_that_hangs_takes_none_of_the_services_time() {
        let (given, grace) = mpsc::channel();
        let over = Arc::new(AtomicBool::new(false));
        let stopped = Arc::new(Mutex::new(Vec::new()));
        let mut with = config(vec![Arc::new(Part {
            name: "A",
            how: How::Stops,
            stopped: stopped.clone(),
        })]);
        with.upstream = Some(Upstream::new(Arc::new(Hung {
            fake: Fake::new(),
            given,
            over: over.clone(),
        })));
        let budget = with.grace;
        let backend = start(with).unwrap();
        // Answered only once the services started: one still starting would get no stop.
        backend.call_raw("Data.Get", json!([])).wait_blocking().ok();
        let shut = std::thread::spawn(move || backend.shutdown());
        let grace = grace.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(grace < budget, "{grace:?} of {budget:?}");
        while stopped.lock().unwrap().is_empty() {
            assert!(!over.load(Ordering::Relaxed), "stopped after the program");
            std::thread::sleep(Duration::from_millis(5));
        }
        shut.join().unwrap();
        assert!(over.load(Ordering::Relaxed), "the program was left behind");
    }

    struct Reader {
        go: async_channel::Receiver<()>,
        read: mpsc::Sender<(usize, Result<(), StreamError>)>,
    }

    impl Service for Reader {
        fn name(&self) -> &'static str {
            "Reader"
        }

        fn register(self: Arc<Self>, to: &mut Registry) {
            to.stream(
                StreamName::GitGraph,
                |this: Arc<Self>, ctx: Ctx, mut stream: ServerStream| async move {
                    let over = vec![0; stream_limit(StreamName::GitGraph) + 1];
                    let sent = stream.send(over);
                    this.go.recv().await.ok();
                    let mut count = 0;
                    loop {
                        // The cancel is looked at first: it must not come before the messages.
                        let cancelled = pin!(ctx.cancelled());
                        let next = pin!(stream.recv());
                        match select(cancelled, next).await {
                            Either::Right((Some(_), _)) => count += 1,
                            Either::Left(_) | Either::Right((None, _)) => break,
                        }
                    }
                    ctx.cancelled().await;
                    this.read.send((count, sent)).unwrap();
                    Ok(())
                },
            );
        }
    }

    #[test]
    fn a_stream_keeps_what_was_sent_before_its_close_and_its_limit() {
        for messages in [0, 10] {
            let (release, go) = async_channel::bounded(1);
            let (read, done) = mpsc::channel();
            let backend = start(config(vec![Arc::new(Reader { go, read })])).unwrap();
            let stream = backend.open_stream(StreamName::GitGraph).unwrap();
            for _ in 0..messages {
                stream.send(vec![1]).unwrap();
            }
            drop(stream);
            release.send_blocking(()).unwrap();
            let got = done.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(got, (messages, Err(StreamError::TooLarge)));
            backend.shutdown();
        }
    }

    #[test]
    fn the_data_program_is_behind_it() {
        let data = Fake::new();
        data.answer_later();
        let mut with = config(vec![Arc::new(Probe)]);
        with.upstream = Some(Upstream::new(data.clone()));
        let backend = start(with).unwrap();
        echo(&backend).wait_blocking().unwrap();
        let events = backend.events();
        events.try_recv().unwrap();

        let answer = backend.call_raw("Data.Get", json!([1]));
        let open = data.take_calls();
        for channel in ["shell:windowReopened", "kira:data:changed"] {
            data.emit(Event {
                channel: channel.into(),
                window: None,
                focused: false,
                payload: Json::Null,
            });
        }
        data.answer(open[0].id, Ok(json!({"got": open[0].args})));
        assert_eq!(answer.wait_blocking().unwrap(), json!({"got": [1]}));
        // Sent before the result, so queued before it.
        assert_eq!(events.try_recv().unwrap().channel, "kira:data:changed");
        assert!(events.try_recv().is_err());

        drop(backend.call_raw("Data.Get", json!([])));
        assert_eq!(data.take_cancelled().len(), 1);

        data.exit("killed");
        assert!(matches!(
            backend.call_raw("Data.Get", json!([])).wait_blocking(),
            Err(CallError::BackendGone(_))
        ));
        echo(&backend).wait_blocking().unwrap();
    }
}
