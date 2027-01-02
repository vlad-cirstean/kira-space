//! The event watcher and the per-window streams against a fake engine.

#[cfg(test)]
mod fake;

#[cfg(test)]
mod cases {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use kira_backend::Backend;
    use kira_backend::message::Events;
    use kira_service::Ctx;
    use kira_svc_docker::disk::Sizes;
    use kira_svc_docker::engine::Engine;
    use kira_svc_docker::exec::Execs;
    use kira_svc_docker::logs::Logs;
    use kira_svc_docker::restore::{Timing, Tracker, bridge_probe};
    use kira_svc_docker::stats::Hub;
    use kira_svc_docker::watcher::Watcher;
    use kira_svc_store::Db;
    use kira_svc_store::steps::KIRA;
    use kira_wire::docker::{ExecOpenArgs, LogsOpenArgs, RestoreArgs};
    use serde_json::{Value, json};

    use crate::fake::{Answer, Fake, Seen, env};

    struct Bench {
        backend: Arc<dyn Backend>,
        ctx: Ctx,
        engine: Arc<Engine>,
        fake: Fake,
    }

    impl Bench {
        fn new(route: impl Fn(&Seen) -> Answer + Send + Sync + 'static) -> Self {
            let fake = Fake::start(route);
            let (backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
            let host = format!("tcp://127.0.0.1:{}", fake.port);
            let engine = Arc::new(Engine::new(ctx.clone(), env(&[("DOCKER_HOST", host)])));
            Self {
                backend,
                ctx,
                engine,
                fake,
            }
        }

        fn run<T: Send + 'static>(&self, work: impl Future<Output = T> + Send + 'static) -> T {
            kira_service::testkit::wait(&self.ctx, work).unwrap()
        }

        fn events(&self) -> Events {
            self.backend.events()
        }
    }

    fn ok(value: Value) -> Answer {
        (200, value.to_string())
    }

    /// The payloads of `channel`, until `enough` says so.
    async fn gather(
        events: &Events,
        channel: &str,
        enough: impl Fn(&[Value]) -> bool,
    ) -> Vec<Value> {
        let mut seen = Vec::new();
        let gathered = tokio::time::timeout(Duration::from_secs(10), async {
            while !enough(&seen) {
                let event = events.recv().await.unwrap();
                if event.channel == channel {
                    seen.push(serde_json::to_value(&event.payload).unwrap());
                }
            }
        });
        gathered
            .await
            .unwrap_or_else(|_| panic!("{channel}: got {seen:?}"));
        seen
    }

    #[test]
    fn status_reads_info_and_classifies_a_refusal() {
        let bench = Bench::new(|seen| match seen.call().as_str() {
            "GET /info" => ok(json!({"ServerVersion": "29.0", "NCPU": 4, "Future": true})),
            _ => ok(json!("OK")),
        });
        let engine = bench.engine.clone();
        let status = bench.run(async move { engine.status(false).await });
        assert_eq!(status.state, "ok", "{status:?}");
        let info = status.engine.unwrap();
        assert_eq!((info.version.as_str(), info.cpus), ("29.0", 4));

        let (_backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
        // Nothing listens on port 1.
        let host = "tcp://127.0.0.1:1".to_owned();
        let down = Engine::new(ctx.clone(), env(&[("DOCKER_HOST", host)]));
        let status = kira_service::testkit::wait(&ctx, async move { down.status(true).await });
        let status = status.unwrap();
        assert_eq!(
            (status.state.as_str(), status.reason.as_str()),
            ("unavailable", "unreachable")
        );
    }

    #[test]
    fn a_burst_of_engine_events_is_one_change_of_sorted_kinds() {
        let lines = [
            json!({"Type": "volume", "Action": "create"}),
            json!({"Type": "container", "Action": "exec_start: sh"}),
            json!({"Type": "container", "Action": "die"}),
        ];
        let body: String = lines.iter().map(|line| format!("{line}\n")).collect();
        let bench = Bench::new(move |_| (200, body.clone()));
        let (kicks, kicked) = std::sync::mpsc::channel();
        let watcher = Watcher::new(
            bench.ctx.clone(),
            bench.engine.clone(),
            Box::new(move || kicks.send(()).unwrap()),
        );
        let events = bench.events();
        let watching = watcher.clone();
        let changed = bench.run(async move {
            watching.watch("w1");
            gather(&events, "kira:docker:changed", |seen| !seen.is_empty()).await
        });
        assert_eq!(changed[0], json!({"kinds": ["container", "volume"]}));
        assert!(kicked.try_recv().is_ok());
        watcher.unwatch("w1");
        assert!(!watcher.watching());
    }

    /// One frame of a multiplexed log stream.
    fn frame(stream: char, text: &str) -> String {
        let length = u8::try_from(text.len()).unwrap();
        format!("{stream}\0\0\0\0\0\0{}{text}", char::from(length))
    }

    #[test]
    fn logs_split_both_streams_and_say_when_they_end() {
        let bench = Bench::new(|seen| {
            if seen.target.contains("/logs?") {
                let body = [frame('\u{1}', "one\ntw"), frame('\u{2}', "bad\r\n")];
                (200, body.concat() + &frame('\u{1}', "o\n"))
            } else {
                ok(json!({"Config": {"Tty": false}}))
            }
        });
        let logs = Logs::new(bench.ctx.clone(), bench.engine.clone());
        let events = bench.events();
        let got = bench.run(async move {
            let args = LogsOpenArgs {
                window_key: "w1".to_owned(),
                stream_id: "s1".to_owned(),
                container_id: "abc".to_owned(),
                tail: -1,
                ..LogsOpenArgs::default()
            };
            logs.open(args).await.unwrap();
            gather(&events, "kira:docker:logs", |seen| {
                seen.iter().any(|event| event["ended"] == true)
            })
            .await
        });
        let lines: Vec<(Value, Value)> = got
            .iter()
            .flat_map(|event| event["lines"].as_array().unwrap())
            .map(|line| (line["stream"].clone(), line["text"].clone()))
            .collect();
        let want = [("stdout", "one"), ("stderr", "bad"), ("stdout", "two")];
        assert_eq!(lines, want.map(|(s, t)| (json!(s), json!(t))));
        assert!(
            bench
                .fake
                .calls()
                .iter()
                .any(|call| call.contains("follow=0&tail=all"))
        );
    }

    fn shell_engine(create_delay: Duration) -> Bench {
        Bench::new(move |seen| {
            let call = seen.call();
            if call.ends_with("/exec") {
                std::thread::sleep(create_delay);
                (201, json!({"Id": "e1"}).to_string())
            } else if call.contains("/exec/e1/json") {
                ok(json!({"ExitCode": 7}))
            } else {
                ok(json!({}))
            }
        })
    }

    fn exec_args() -> ExecOpenArgs {
        ExecOpenArgs {
            window_key: "w1".to_owned(),
            terminal_id: "t1".to_owned(),
            container_id: "abc".to_owned(),
            cols: 80,
            rows: 24,
        }
    }

    fn output(events: &[Value]) -> String {
        let bytes: Vec<u8> = events
            .iter()
            .filter_map(|event| event["data"].as_str())
            .flat_map(|data| STANDARD.decode(data).unwrap())
            .collect();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn a_shell_echoes_and_reports_its_exit_code() {
        let bench = shell_engine(Duration::ZERO);
        let execs = Execs::new(bench.ctx.clone(), bench.engine.clone());
        let events = bench.events();
        let got = bench.run(async move {
            execs.open(exec_args()).await.unwrap();
            execs.write("t1", &STANDARD.encode("ls\n")).await.unwrap();
            let mut got = gather(&events, "kira:docker:exec", |seen| {
                output(seen).contains("ls\n")
            })
            .await;
            execs.write("t1", &STANDARD.encode("exit\n")).await.unwrap();
            got.extend(
                gather(&events, "kira:docker:exec", |seen| {
                    seen.iter().any(|event| event["exited"] == true)
                })
                .await,
            );
            got
        });
        assert_eq!(output(&got), "hello\r\nls\n");
        assert_eq!(got.last().unwrap()["exitCode"], 7);
        let resized = bench.fake.calls();
        assert!(resized.iter().any(|call| call.contains("/exec/e1/resize?")));
        let seen = bench.fake.seen();
        let created = seen.iter().find(|seen| seen.call().ends_with("/exec"));
        assert_eq!(created.unwrap().body["Tty"], true);
    }

    #[test]
    fn a_window_closing_while_a_shell_opens_ends_it_with_a_conflict() {
        let bench = shell_engine(Duration::from_millis(500));
        let execs = Arc::new(Execs::new(bench.ctx.clone(), bench.engine.clone()));
        let failed = bench.run(async move {
            let opening = execs.clone();
            let open = tokio::spawn(async move { opening.open(exec_args()).await });
            tokio::time::sleep(Duration::from_millis(200)).await;
            // An engine switch leaves an exec being opened; only its window ends it.
            execs.end_all();
            assert!(!open.is_finished());
            execs.close_window("w1");
            open.await.unwrap().unwrap_err()
        });
        assert_eq!(failed.code, "E_CONFLICT");
    }

    #[test]
    fn stats_reach_the_window_that_shows_a_container() {
        let sample =
            json!({"pids_stats": {"current": 3}, "memory_stats": {"usage": 10, "limit": 100}});
        let bench = Bench::new(move |_| (200, format!("{sample}\n")));
        let hub = Hub::new(bench.ctx.clone(), bench.engine.clone());
        let events = bench.events();
        let got = bench.run(async move {
            hub.subscribe("w1", vec!["abc".to_owned()]);
            let got = gather(&events, "kira:docker:stats", |seen| !seen.is_empty()).await;
            hub.unsubscribe("w1");
            got
        });
        assert_eq!(got[0]["samples"][0]["pids"], 3);
        assert_eq!(got[0]["samples"][0]["memPercent"], 10.0);
    }

    #[test]
    fn a_stats_stream_is_shared_kept_and_ended_with_its_last_window() {
        let bench = Bench::new(|_| (200, String::new()));
        let hub = Hub::new(bench.ctx.clone(), bench.engine.clone());
        let opened = |id: &'static str| format!("GET /containers/{id}/stats?");
        let closed = |id: &'static str| format!("CLOSED /containers/{id}/stats?");
        let fake = &bench.fake;
        let count = |part: String| {
            let seen = fake.seen();
            seen.iter()
                .filter(|seen| seen.call().contains(&part))
                .count()
        };
        let until = |part: String, want: usize| {
            for _ in 0..200 {
                if count(part.clone()) == want {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("{part}: {:?}", fake.calls());
        };
        let both = vec!["a".to_owned(), "b".to_owned()];
        hub.subscribe("w1", both);
        hub.subscribe("w2", vec!["a".to_owned()]);
        until(opened("a"), 1);
        until(opened("b"), 1);
        hub.subscribe("w1", vec!["b".to_owned(), "c".to_owned()]);
        until(opened("c"), 1);
        hub.unsubscribe("w2");
        until(closed("a"), 1);
        assert_eq!((count(opened("a")), count(opened("b"))), (1, 1));
        assert_eq!(count(closed("b")), 0);
        hub.reset();
        until(closed("b"), 1);
        until(closed("c"), 1);
    }

    #[test]
    fn two_callers_share_one_measure_of_a_container() {
        let bench = Bench::new(|seen| {
            if seen.target.contains("size=1") {
                std::thread::sleep(Duration::from_millis(300));
            }
            ok(json!({"SizeRw": 5, "SizeRootFs": 50}))
        });
        let sizes = Sizes::new(bench.ctx.clone(), bench.engine.clone());
        let (first, second) = bench.run(async move {
            tokio::join!(sizes.container_size("abc"), sizes.container_size("abc"))
        });
        assert_eq!(first.unwrap(), second.unwrap());
        let calls = bench.fake.calls();
        assert_eq!(
            calls.iter().filter(|call| call.contains("size=1")).count(),
            1
        );
    }

    #[test]
    fn an_engine_switch_tells_the_restore_state_once() {
        let id = Arc::new(Mutex::new("engine-a"));
        let answered = id.clone();
        let bench = Bench::new(move |seen| match seen.call().as_str() {
            "GET /info" => ok(json!({"ID": *answered.lock().unwrap()})),
            "GET /networks/bridge" => ok(json!({"Id": "boot"})),
            _ => ok(json!([])),
        });
        let db = Db::new(kira_svc_store::testkit::fresh(KIRA).unwrap());
        let tracker = Tracker::new(
            &bench.ctx,
            bench.engine.clone(),
            db,
            Timing::default(),
            bridge_probe(),
            Box::new(|| false),
        );
        let events = bench.events();
        let told = bench.run(async move {
            for engine in ["engine-a", "engine-a", "engine-b", "engine-b"] {
                *id.lock().unwrap() = engine;
                tracker.state_now().await;
            }
            let first = gather(&events, "kira:docker:restore", |seen| !seen.is_empty()).await;
            let more = tokio::time::timeout(Duration::from_millis(200), events.recv()).await;
            (first.len(), more.is_err())
        });
        assert_eq!(told, (1, true));
    }

    #[test]
    fn a_restarted_engine_leaves_its_containers_to_restore() {
        // The bridge network's id, and whether the one container runs.
        let engine_state = Arc::new(Mutex::new(("boot-1", true)));
        let seen_by_route = engine_state.clone();
        let bench = Bench::new(move |seen| {
            let (boot, running) = *seen_by_route.lock().unwrap();
            let state = if running { "running" } else { "exited" };
            match seen.call().as_str() {
                "GET /info" => ok(json!({"ID": "engine-1"})),
                "GET /networks/bridge" => ok(json!({"Id": boot})),
                "GET /containers/json?all=1" => ok(json!([
                    {"Id": "c1", "Names": ["/web"], "State": state},
                ])),
                "POST /containers/c1/start" => {
                    seen_by_route.lock().unwrap().1 = true;
                    (204, String::new())
                }
                _ => ok(json!({"HostConfig": {"RestartPolicy": {"Name": "no"}}})),
            }
        });
        let db = Db::new(kira_svc_store::testkit::fresh(KIRA).unwrap());
        let tracker = Tracker::new(
            &bench.ctx,
            bench.engine.clone(),
            db.clone(),
            Timing::default(),
            bridge_probe(),
            Box::new(|| false),
        );
        let events = bench.events();
        let ctx = bench.ctx.clone();
        let engine = bench.engine.clone();
        bench.run(async move {
            assert_eq!(tracker.state_now().await.state, "none");
            *engine_state.lock().unwrap() = ("boot-2", false);
            let pending = tracker.state_now().await;
            assert_eq!(pending.state, "pending");
            assert_eq!(pending.items[0].status, "restorable");
            gather(&events, "kira:docker:restore", |seen| !seen.is_empty()).await;

            // What was stored outlives the tracker.
            let after = Tracker::new(
                &ctx,
                engine,
                db,
                Timing::default(),
                bridge_probe(),
                Box::new(|| false),
            );
            assert_eq!(after.state_now().await.state, "pending");
            let refused = after.restore(restore_args("other")).await.unwrap_err();
            assert_eq!(refused.code, "E_BAD_REQUEST");
            let done = after.restore(restore_args("c1")).await.unwrap();
            assert!(done.items[0].ok, "{done:?}");
            assert_eq!(after.current().state, "none");
            let late = after.dismiss("engine-1").await.unwrap_err();
            assert_eq!(late.code, "E_CONFLICT");
        });
        assert!(
            bench
                .fake
                .calls()
                .contains(&"POST /containers/c1/start".to_owned())
        );
    }

    fn restore_args(id: &str) -> RestoreArgs {
        RestoreArgs {
            engine_id: "engine-1".to_owned(),
            ids: vec![id.to_owned()],
        }
    }
}
