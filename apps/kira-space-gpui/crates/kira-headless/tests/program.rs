//! The program itself: started as the app starts a backend, and by hand for signals and exit codes.

#[cfg(test)]
mod cases {
    use std::fs;
    use std::io::{BufReader, Read, Write};
    use std::path::PathBuf;
    use std::process::{Child, Command, ExitStatus, Stdio};
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};

    use kira_backend::fake::FakeHost;
    use kira_backend::frame::{Frame, Lane, PROTOCOL};
    use kira_backend::message::Control;
    use kira_backend::{Backend, CallError, StartOptions, codes};
    use kira_wire::{Json, SCHEMA_HASH};
    use rustix::process::{Pid, Signal, kill_process};
    use serde_json::json;

    use futures_util as _;
    use jiff as _;
    use kira_assembly as _;
    use kira_service as _;
    use serde as _;
    use serde_path_to_error as _;
    use signal_hook as _;
    use tracing as _;

    /// Read at run time: `cargo check` sets no path at compile time.
    fn program() -> String {
        std::env::var("CARGO_BIN_EXE_kira-headless").unwrap()
    }

    fn home(name: &str) -> PathBuf {
        let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("headless-{}-{name}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        home
    }

    fn within<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(run()));
        rx.recv_timeout(Duration::from_secs(30)).unwrap()
    }

    fn start(name: &str) -> Arc<dyn Backend> {
        let mut options = StartOptions::new(program(), "test");
        options.envs = vec![("KIRA_SPACE_HOME".into(), home(name).into())];
        options.host = Some(Arc::new(FakeHost::default()));
        kira_backend::start(options).unwrap()
    }

    fn ask(backend: &Arc<dyn Backend>, method: &str, args: Json) -> Result<Json, CallError> {
        let call = backend.call_raw(method, args);
        within(move || call.wait_blocking())
    }

    fn code(result: Result<Json, CallError>) -> String {
        match result {
            Err(CallError::Remote(error)) => error.code,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_answers_after_a_panic_and_a_dropped_call_and_quits() {
        let backend = start("calls");
        let echo = || ask(&backend, "RustTest.Echo", json!([{ "a": 1 }]));
        assert_eq!(echo(), Ok(json!({ "a": 1 })));
        assert_eq!(
            code(ask(&backend, "RustTest.Panic", json!([]))),
            codes::INTERNAL
        );
        ask(&backend, "RustTest.PanicTask", json!([])).unwrap();
        assert_eq!(echo(), Ok(json!({ "a": 1 })));
        assert_eq!(ask(&backend, "RustTest.HostEcho", json!([])), Ok(json!("")));
        assert_eq!(
            code(ask(&backend, "ConnectionsService.List", json!([]))),
            codes::UNAVAILABLE
        );

        let events = backend.events();
        ask(&backend, "RustTest.Emit", json!(["said"])).unwrap();
        assert_eq!(events.try_recv().unwrap().payload, "said");

        drop(backend.call_raw("RustTest.Hold", json!([])));
        assert_eq!(echo(), Ok(json!({ "a": 1 })));

        // The stand-in host has no answer for `app.exit`; the stop goes on.
        backend.quit();
        within(move || while events.recv_blocking().is_ok() {});
    }

    // Linux only: the sidecar's process is found through `/proc/<pid>/environ`.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_go_client_gets_an_answer_to_every_call_it_cancels() {
        let driver = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("cancel-driver-{}", std::process::id()));
        let built = Command::new("go")
            .args(["build", "-o"])
            .arg(&driver)
            .arg("./apps/kira-space-gpui/crates/kira-headless/testdata/cancel")
            .current_dir(kira_backend::testkit::repo_root().unwrap())
            .status()
            .unwrap();
        assert!(built.success(), "{built}");
        let ran = Command::new(&driver)
            .arg(program())
            .arg(SCHEMA_HASH)
            .env("KIRA_SPACE_HOME", home("cancel"))
            .output()
            .unwrap();
        fs::remove_file(&driver).unwrap();
        let stderr = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{stderr}");
    }

    #[test]
    fn a_real_data_program_serves_data_until_it_dies() {
        let _machine = kira_backend::testkit::shared();
        let home = kira_backend::testkit::Home::new().unwrap();
        let mut options = StartOptions::new("/usr/bin/env", "test");
        options.args = home.environment();
        // The data program still locks the home it is given: it keeps the one `processes` looks
        // for, and this program takes another.
        let mut core = std::ffi::OsString::from("KIRA_SPACE_HOME=");
        core.push(home.root.join("core"));
        options.args.push(core);
        options.args.push(program().into());
        options.args.push("--data-program".into());
        options
            .args
            .push(kira_backend::testkit::sidecar().unwrap().into());
        options.args.push("--data-home".into());
        options.args.push(home.root.join("space").into());
        options.host = Some(Arc::new(FakeHost::default()));
        let backend = kira_backend::start(options).unwrap();
        let events = backend.events();

        let connection = json!([{
            "name": "fixture", "kind": "sqlite", "color": "blue", "mode": "fields",
            "database": home.work().join("fixture.db"), "options": {},
            "mcpReadMode": "deny", "mcpWriteMode": "deny", "mcpDdlMode": "deny",
        }]);
        let created = ask(&backend, "ConnectionsService.Create", connection).unwrap();
        assert_eq!(created["name"], "fixture");
        let changed = within({
            let events = events.clone();
            move || {
                std::iter::from_fn(|| events.recv_blocking().ok())
                    .find(|event| event.channel == "kira:connections:changed")
            }
        });
        assert!(changed.is_some());

        let built = kira_backend::testkit::sidecar().unwrap();
        let program_name = built.file_name().map(ToOwned::to_owned);
        let data_program = kira_backend::testkit::eventually("the data program", || {
            home.processes().unwrap().into_iter().find(|process| {
                fs::read_link(PathBuf::from(process).join("exe"))
                    .is_ok_and(|exe| exe.file_name() == program_name.as_deref())
            })
        })
        .unwrap();
        let pid = data_program.rsplit('/').next().unwrap().parse().unwrap();
        kill_process(Pid::from_raw(pid).unwrap(), Signal::KILL).unwrap();
        kira_backend::testkit::eventually("data calls to fail", || {
            matches!(
                ask(&backend, "ConnectionsService.List", json!([])),
                Err(CallError::Remote(error)) if error.code == codes::UNAVAILABLE
            )
            .then_some(())
        })
        .unwrap();
        assert_eq!(
            ask(&backend, "RustTest.Echo", json!([1])),
            Ok(json!(1)),
            "the rest still answers"
        );
        backend.shutdown();
    }

    /// The program without a client but this.
    struct Raw {
        child: Child,
    }

    impl Raw {
        fn start(name: &str) -> Self {
            let child = Command::new(program())
                .env("KIRA_SPACE_HOME", home(name))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            Self { child }
        }

        fn send(&mut self, id: u64, message: &Control) {
            let mut bytes = Vec::new();
            Frame {
                lane: Lane::Control,
                more: false,
                id,
                payload: serde_json::to_vec(message).unwrap(),
            }
            .encode(&mut bytes)
            .unwrap();
            self.child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(&bytes)
                .unwrap();
        }

        fn signal(&self, signal: Signal) {
            let pid = Pid::from_raw(self.child.id().cast_signed()).unwrap();
            kill_process(pid, signal).unwrap();
        }

        fn exit(&mut self) -> ExitStatus {
            let end = Instant::now() + Duration::from_secs(30);
            loop {
                if let Some(status) = self.child.try_wait().unwrap() {
                    return status;
                }
                assert!(Instant::now() < end, "it did not end");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    impl Drop for Raw {
        fn drop(&mut self) {
            self.child.kill().ok();
            self.child.wait().ok();
        }
    }

    fn hello() -> Control {
        Control::Hello {
            protocol: PROTOCOL,
            schema: SCHEMA_HASH.into(),
            app: "test".into(),
        }
    }

    #[test]
    fn sigquit_names_what_runs_and_sigterm_stops_it_with_clean_output() {
        let mut program = Raw::start("signals");
        let mut output = BufReader::new(program.child.stdout.take().unwrap());
        let first = Frame::read(&mut output).unwrap().unwrap();
        assert_eq!(first.lane, Lane::Control);
        program.send(0, &hello());
        let call = |method: &str, args: Json| Control::Call {
            method: method.into(),
            args,
        };
        program.send(1, &call("RustTest.Hold", json!([])));
        program.send(2, &call("RustTest.Echo", json!([1])));
        // The second answer means the first call is running.
        assert_eq!(Frame::read(&mut output).unwrap().unwrap().id, 2);

        program.signal(Signal::QUIT);
        let mut stderr = BufReader::new(program.child.stderr.take().unwrap());
        let said = within(move || {
            let mut said = Vec::new();
            let mut byte = [0];
            while byte != *b"\n" && stderr.read(&mut byte).unwrap() == 1 {
                said.push(byte[0]);
            }
            // Kept drained, so that the program never blocks on it.
            std::thread::spawn(move || std::io::copy(&mut stderr, &mut std::io::sink()));
            String::from_utf8(said).unwrap()
        });
        // Whether the call or the log's tasks came first depends on timing.
        let names = said.strip_prefix("running: ").unwrap().trim_end();
        let mut names: Vec<&str> = names.split(", ").collect();
        names.sort_unstable();
        assert_eq!(names, ["RustTest.Hold", "op log flush", "op log writer"]);

        program.signal(Signal::TERM);
        // Every byte that follows is part of a frame.
        let ids = within(move || {
            let mut ids = Vec::new();
            while let Some(frame) = Frame::read(&mut output).unwrap() {
                ids.push(frame.id);
            }
            ids
        });
        assert_eq!(ids, [1]);
        assert!(program.exit().success());
    }

    #[test]
    fn a_second_start_on_a_held_home_leaves() {
        let mut first = Raw::start("held");
        first.send(0, &hello());
        let mut output = BufReader::new(first.child.stdout.take().unwrap());
        // It greets only once it holds the home.
        Frame::read(&mut output).unwrap().unwrap();
        let held = home("held");
        for (args, code) in [
            (Vec::new(), 0),
            (vec!["upgrade".into(), "--home".into(), held.clone()], 1),
        ] {
            let ran = Command::new(program())
                .args(args)
                .env("KIRA_SPACE_HOME", &held)
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert_eq!(ran.status.code(), Some(code));
            assert!(ran.stdout.is_empty());
            let said = String::from_utf8_lossy(&ran.stderr);
            assert_eq!(said.contains("another instance"), code == 1, "{said}");
        }
        drop(first.child.stdin.take());
        assert!(first.exit().success());
    }

    #[test]
    fn end_of_input_stops_it() {
        let mut program = Raw::start("eof");
        program.send(0, &hello());
        drop(program.child.stdin.take());
        assert!(program.exit().success());
    }

    #[test]
    fn bad_options_end_it_with_code_2() {
        let home = home("options");
        let path = home.join("options.json");
        fs::write(&path, r#"{"version":1,"phone":{"port":1}}"#).unwrap();
        for (options, named) in [
            (path, "port"),
            (home.join("absent.json"), "KIRA_TEST_OPTIONS"),
        ] {
            let ran = Command::new(program())
                .env("KIRA_SPACE_HOME", &home)
                .env("KIRA_TEST_OPTIONS", options)
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert_eq!(ran.status.code(), Some(2));
            assert!(ran.stdout.is_empty());
            let why = String::from_utf8_lossy(&ran.stderr);
            assert!(why.contains(named), "{why}");
        }
    }
}
