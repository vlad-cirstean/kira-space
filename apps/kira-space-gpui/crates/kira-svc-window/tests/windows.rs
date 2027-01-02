//! The windows against a stand-in app.

#[cfg(test)]
mod cases {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use kira_backend::Backend;
    use kira_backend::fake::FakeHost;
    use kira_backend::message::WireError;
    use kira_service::testkit;
    use kira_svc_store::Db;
    use kira_svc_store::steps::KIRA;
    use kira_svc_tabs::{TabsService, windows};
    use kira_svc_window::{Deps, WindowService};
    use kira_wire::appstorage::{WindowBounds, WindowRecord};
    use kira_wire::bridge::{
        LIFECYCLE_SERVICE_CLOSE_DISCARDING, LIFECYCLE_SERVICE_FLUSHED,
        LIFECYCLE_SERVICE_SET_UNSAVED, LIFECYCLE_SERVICE_WINDOW_FLUSHED, LifecycleFlushedArgs,
        LifecycleSetUnsavedArgs, LifecycleWindowArgs, LifecycleWindowFlushedArgs,
        WINDOWS_SERVICE_OPEN_NEW,
    };
    use kira_wire::hostcall::{
        CloseAction, Empty, WINDOW_CLOSE, WINDOW_OPEN, WindowEvent, WindowResult, WindowState,
    };
    use tempfile as _;
    use tokio as _;
    use tracing as _;

    struct Rig {
        backend: Arc<dyn Backend>,
        db: Db,
        host: Arc<FakeHost>,
        _home: tempfile::TempDir,
    }

    /// A backend over stored windows `a` and `b`, whose app answers `window.open` with `open`.
    fn rig(open: impl Fn() -> Result<WindowResult, ()> + Send + Sync + 'static) -> Rig {
        let home = tempfile::tempdir().unwrap();
        let db = Db::open(&home.path().join("kira.db"), KIRA).unwrap();
        let host = Arc::new(FakeHost::default());
        host.on(WINDOW_OPEN, move |_| {
            open().map(|_| Empty {}).map_err(|()| WireError::default())
        });
        host.on(WINDOW_CLOSE, |_| Ok(WindowResult { found: true }));
        let tabs = TabsService::new(db.clone());
        let service = WindowService::new(Deps {
            db: db.clone(),
            tabs,
            settings: kira_svc_settings::testkit::fresh().unwrap(),
            wayland: false,
            restarted: true,
            closed: Vec::new(),
            woke: Vec::new(),
            work: Vec::new(),
        });
        let (backend, _) = testkit::start(vec![service]).unwrap();
        backend.serve_host(host.clone());
        Rig {
            backend,
            db,
            host,
            _home: home,
        }
    }

    fn stored(rig: &Rig) -> Vec<WindowRecord> {
        rig.db
            .blocking_read(|conn| windows::list_all(conn).unwrap())
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn opens(rig: &Rig) -> usize {
        let calls = rig.host.calls();
        calls.iter().filter(|c| c.method == "window.open").count()
    }

    fn report(rig: &Rig, event: WindowEvent, key: &str, bounds: Option<WindowBounds>) {
        rig.backend.report_window(WindowState {
            event,
            key: key.into(),
            bounds,
            accelerator: String::new(),
        });
    }

    fn ok() -> Result<WindowResult, ()> {
        Ok(WindowResult { found: true })
    }

    /// The first window's key and a further one's.
    fn two_windows(rig: &Rig) -> (String, String) {
        until("first window", || opens(rig) == 1);
        rig.backend
            .call(WINDOWS_SERVICE_OPEN_NEW, [])
            .wait_blocking()
            .unwrap();
        let keys: Vec<String> = stored(rig).into_iter().map(|w| w.key).collect();
        (keys[0].clone(), keys[1].clone())
    }

    fn closing(rig: &Rig, key: &str) -> CloseAction {
        rig.backend
            .request_close(key)
            .wait_blocking()
            .unwrap()
            .action
    }

    fn unsaved(rig: &Rig, key: &str, count: i64) {
        let args = LifecycleSetUnsavedArgs {
            window_key: key.into(),
            count,
        };
        rig.backend
            .call(LIFECYCLE_SERVICE_SET_UNSAVED, (args,))
            .wait_blocking()
            .unwrap();
    }

    #[test]
    fn a_close_is_held_for_unsaved_files_and_the_last_window_hides() {
        let rig = rig(ok);
        let (a, b) = two_windows(&rig);
        unsaved(&rig, &b, 1);
        assert_eq!(closing(&rig, &b), CloseAction::HELD);
        let args = LifecycleWindowArgs {
            window_key: b.clone(),
        };
        rig.backend
            .call(LIFECYCLE_SERVICE_CLOSE_DISCARDING, (args,))
            .wait_blocking()
            .unwrap();
        assert_eq!(closing(&rig, &b), CloseAction::CLOSE);
        report(&rig, WindowEvent::CLOSED, &b, None);
        until("the row goes", || stored(&rig).len() == 1);

        // The last real window hides and keeps its row, and asks again next time.
        assert_eq!(closing(&rig, &a), CloseAction::HIDE);
        assert_eq!(closing(&rig, &a), CloseAction::HIDE);
        assert_eq!(closing(&rig, "gone"), CloseAction::CLOSE);
        assert_eq!(stored(&rig).len(), 1);
        rig.backend.shutdown();
    }

    #[test]
    fn a_second_close_during_the_flush_gets_its_answer() {
        let rig = rig(ok);
        let (_, b) = two_windows(&rig);
        let first = rig.backend.request_close(&b);
        let second = rig.backend.request_close(&b);
        let acked = LifecycleWindowFlushedArgs {
            window_key: b.clone(),
        };
        rig.backend
            .call(LIFECYCLE_SERVICE_WINDOW_FLUSHED, (acked,))
            .wait_blocking()
            .unwrap();
        assert_eq!(first.wait_blocking().unwrap().action, CloseAction::CLOSE);
        assert_eq!(second.wait_blocking().unwrap().action, CloseAction::CLOSE);
        rig.backend.shutdown();
    }

    #[test]
    fn a_refused_window_is_dropped_and_its_row_stays() {
        let refuse = Arc::new(AtomicBool::new(true));
        let refusing = refuse.clone();
        let rig = rig(move || {
            if refusing.load(Ordering::SeqCst) {
                Err(())
            } else {
                ok()
            }
        });
        until("the open", || opens(&rig) == 1);
        let key = stored(&rig)[0].key.clone();
        // A dropped window answers as an unknown one; a kept last window would hide.
        until("the window goes", || {
            closing(&rig, &key) == CloseAction::CLOSE
        });
        assert_eq!(stored(&rig).len(), 1);
        rig.backend.shutdown();
    }

    #[test]
    fn a_slow_window_is_kept() {
        let rig = rig(|| {
            std::thread::sleep(Duration::from_secs(11));
            ok()
        });
        until("the open", || opens(&rig) == 1);
        let key = stored(&rig)[0].key.clone();
        std::thread::sleep(Duration::from_millis(10_500));
        assert_eq!(closing(&rig, &key), CloseAction::HIDE);
        rig.backend.shutdown();
    }

    #[test]
    fn bounds_are_written_once_the_window_rests() {
        let rig = rig(ok);
        until("first window", || opens(&rig) == 1);
        let key = stored(&rig)[0].key.clone();
        let bounds = |x: f64| {
            Some(WindowBounds {
                x,
                y: 2.0,
                width: 3.0,
                height: 4.0,
            })
        };
        report(&rig, WindowEvent::BOUNDS, &key, bounds(1.0));
        report(&rig, WindowEvent::BOUNDS, &key, bounds(9.0));
        until("the write", || stored(&rig)[0].bounds == bounds(9.0));
        rig.backend.shutdown();
    }

    fn flushed(rig: &Rig, key: &str) {
        let args = LifecycleFlushedArgs {
            window_key: key.into(),
        };
        // The backend may end on the last ack, before it answers.
        let _answer = rig
            .backend
            .call(LIFECYCLE_SERVICE_FLUSHED, (args,))
            .wait_blocking();
    }

    #[test]
    fn a_quit_ends_once_every_window_flushed() {
        let rig = rig(ok);
        let (a, b) = two_windows(&rig);
        let events = rig.backend.events();
        let started = Instant::now();
        rig.backend.quit();
        // Asked again while flushing, it changes nothing.
        rig.backend.quit();
        until("the flush request", || {
            std::iter::from_fn(|| events.try_recv().ok())
                .any(|e| e.channel == "kira:app:flushBeforeClose")
        });
        flushed(&rig, &a);
        assert!(!rig.backend.is_gone());
        flushed(&rig, &b);
        while events.recv_blocking().is_ok() {}
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_quit_does_not_wait_for_a_silent_window() {
        let rig = rig(ok);
        until("first window", || opens(&rig) == 1);
        let events = rig.backend.events();
        let started = Instant::now();
        rig.backend.quit();
        while events.recv_blocking().is_ok() {}
        assert!(started.elapsed() >= Duration::from_secs(2));
    }
}
