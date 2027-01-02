//! The program itself: started as the app starts a backend, and by hand for signals and exit codes.

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/data.rs"]
mod data;

#[cfg(test)]
mod cases {
    use std::fs;
    use std::io::{BufReader, Read, Write};
    use std::path::PathBuf;
    use std::process::{Child, Command, ExitStatus, Stdio};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use kira_backend::fake::FakeHost;
    use kira_backend::frame::{Frame, Lane, PROTOCOL};
    use kira_backend::message::{Control, StreamName};
    use kira_backend::relay::DATA_RESTARTED;
    use kira_backend::testkit::data_program;
    use kira_backend::{Backend, CallError, StartOptions, codes};
    use kira_wire::{Json, SCHEMA_HASH};
    use rustix::process::{Pid, Signal, kill_process};
    use serde_json::json;

    use crate::common::{ask, program, within};
    #[cfg(target_os = "linux")]
    use crate::data::{app, key_file};

    use base64 as _;
    use futures_util as _;
    use jiff as _;
    use kira_assembly as _;
    use kira_service as _;
    use rusqlite as _;
    use serde as _;
    use serde_path_to_error as _;
    use signal_hook as _;
    use tracing as _;

    fn home(name: &str) -> PathBuf {
        let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("headless-{}-{name}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        home
    }

    fn start(name: &str) -> Arc<dyn Backend> {
        let mut options = StartOptions::new(program(), "test");
        options.envs = vec![("KIRA_SPACE_HOME".into(), home(name).into())];
        options.host = Some(Arc::new(FakeHost::default()));
        kira_backend::start(options).unwrap()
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
        // The windows' own events come first.
        let said = std::iter::from_fn(|| events.try_recv().ok()).find(|e| e.payload == "said");
        assert!(said.is_some());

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

    #[cfg(target_os = "linux")]
    #[test]
    fn data_restart() {
        let _machine = kira_backend::testkit::shared();
        let home = kira_backend::testkit::Home::new().unwrap();
        let backend = app(&home, Arc::new(FakeHost::default())).unwrap();
        let events = backend.events();
        let database = home.work().join("fixture.db");
        fs::write(&database, []).unwrap();
        let connection = json!([{
            "name": "fixture", "kind": "sqlite", "color": "blue", "mode": "fields",
            "database": database, "options": {},
            "mcpReadMode": "deny", "mcpWriteMode": "deny", "mcpDdlMode": "deny",
        }]);
        let created = ask(&backend, "ConnectionsService.Create", connection).unwrap();
        let id = created["id"].as_str().unwrap().to_owned();
        ask(
            &backend,
            "ConnectionsService.Connect",
            json!([{ "id": id }]),
        )
        .unwrap();
        let key = fs::read(key_file(&home)).unwrap();

        // A query that never ends.
        let engine = backend.open_stream(StreamName::Engine).unwrap();
        let op = "00000000-0000-4000-8000-000000000001";
        let request = json!({
            "kind": "req", "id": 7, "op": "data:execute",
            "payload": {"opId": op, "tabId": null, "connectionId": id, "path": "", "statements": [
                "with recursive c(n) as (select 1 union all select n + 1 from c) select count(*) from c",
            ]},
        });
        engine.send(serde_json::to_vec(&request).unwrap()).unwrap();
        let recent = {
            let backend = backend.clone();
            move || ask(&backend, "OpsService.Recent", json!([{ "limit": 50 }])).unwrap()
        };
        let row = move |rows: &Json| {
            let rows = rows.as_array().unwrap();
            let mut found = rows.iter().filter(|row| row["id"] == op);
            let first = found.next().cloned();
            assert!(found.next().is_none(), "the row is there twice");
            first
        };
        kira_backend::testkit::eventually("the query to run", || {
            row(&recent()).filter(|row| row["status"] == "running")
        })
        .unwrap();

        let name = data_program().unwrap();
        let process = home
            .processes()
            .unwrap()
            .into_iter()
            .find(|process| {
                fs::read_link(PathBuf::from(process).join("exe"))
                    .is_ok_and(|exe| exe.file_name() == name.file_name())
            })
            .expect("the data program runs");
        let pid = process.rsplit('/').next().unwrap().parse().unwrap();
        kill_process(Pid::from_raw(pid).unwrap(), Signal::KILL).unwrap();
        assert_eq!(
            ask(&backend, "RustTest.Echo", json!([1])),
            Ok(json!(1)),
            "the core still answers"
        );

        let mut restarts = 0;
        within({
            let events = events.clone();
            move || {
                while events.recv_blocking().unwrap().channel != DATA_RESTARTED.name() {}
            }
        });
        restarts += 1;
        let listed = ask(&backend, "ConnectionsService.List", json!([])).unwrap();
        assert_eq!(listed[0]["id"], id.as_str());
        let status = ask(&backend, "ConnectionsService.SecretsStatus", json!([])).unwrap();
        assert_eq!(status["available"], true);
        assert_eq!(fs::read(key_file(&home)).unwrap(), key);
        let lost = row(&recent()).unwrap();
        assert_eq!(lost["status"], "error");
        assert_eq!(lost["error"], "the data program stopped");

        backend.shutdown();
        restarts += std::iter::from_fn(|| events.recv_blocking().ok())
            .filter(|event| event.channel == DATA_RESTARTED.name())
            .count();
        assert_eq!(restarts, 1);
        assert_eq!(home.processes().unwrap(), Vec::<String>::new());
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

    /// The id of the next answer, past events and host calls.
    fn next_reply(output: &mut impl std::io::Read) -> u64 {
        loop {
            let frame = Frame::read(output).unwrap().unwrap();
            if frame.lane == Lane::Control {
                return frame.id;
            }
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
        assert_eq!(next_reply(&mut output), 2);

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
        assert_eq!(
            names,
            [
                "RustTest.Hold",
                "agent context watch",
                "agent hooks",
                "agent sandbox",
                "agent settings watch",
                "agent terminals",
                "agent tool server",
                "configsync-timer",
                "desktop notes",
                "docker restore",
                "docker restore kicks",
                "figures",
                // The first window is asked for and never answered here.
                "first windows",
                "git askpass",
                "keep awake with agents",
                "llmprompts-watch",
                "op log flush",
                "op log writer",
                "runs-watch",
                "window bounds",
                "window rows",
            ]
        );

        program.signal(Signal::TERM);
        // Every byte that follows is part of a frame.
        let ids = within(move || {
            let mut ids = Vec::new();
            while let Some(frame) = Frame::read(&mut output).unwrap() {
                if frame.lane == Lane::Control {
                    ids.push(frame.id);
                }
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
