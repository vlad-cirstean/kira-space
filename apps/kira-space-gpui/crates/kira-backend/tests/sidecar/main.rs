//! The real sidecar on a temporary home: its lifetime, both streams, the host calls and the phone
//! page.
//!
//! Linux only: the harness finds the sidecar's processes through `/proc/<pid>/environ`, and the
//! macOS sidecar ignores `KIRA_INSECURE_SECRETS` and uses the real Keychain, which the temp home
//! lacks.
#![cfg(target_os = "linux")]

mod common;
mod home;
mod latency;
mod relay;
mod services;

use std::fs;
use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::common::{Home, TestResult, eventually, locked};
use kira_backend::fake::{FakeCall, FakeHost};
use kira_backend::message::StreamName;
use kira_backend::{Backend, StartError, StartOptions};
use kira_wire::hostcall::{CloseAction, OsEvent, OsEventKind, WindowEvent, WindowState};
use kira_wire::{
    Json, bridge, channels, connections, gitrpc, gitwire_generated, hostcall, scriptruns, scripts,
    wire_generated,
};
use serde_json::json;

const WAIT: Duration = Duration::from_secs(20);

fn calls_of(host: &FakeHost, method: &str) -> Vec<FakeCall> {
    host.calls()
        .into_iter()
        .filter(|call| call.method == method)
        .collect()
}

/// The keys of the windows the backend asked for, once there are `count`.
fn opened_windows(host: &FakeHost, count: usize) -> TestResult<Vec<String>> {
    eventually("window.open", || {
        let opened = calls_of(host, hostcall::WINDOW_OPEN.name());
        (opened.len() >= count).then(|| {
            opened
                .iter()
                .filter_map(|call| Some(call.args["record"]["key"].as_str()?.to_owned()))
                .collect()
        })
    })
}

fn report(backend: &dyn Backend, event: WindowEvent, key: &str) {
    backend.report_window(WindowState {
        event,
        key: key.into(),
        ..WindowState::default()
    });
}

#[test]
fn boots_refuses_a_second_instance_and_leaves_no_process() -> TestResult {
    let _machine = common::shared();
    let home = Home::new()?;
    // The login shell is still reading its profile whenever the backend ends here.
    fs::write(home.root.join("home/.profile"), "/bin/sleep 60\n")?;
    let host = Arc::new(FakeHost::default());
    let backend = home.start(host.clone())??;
    opened_windows(&host, 1)?;
    assert!(
        !home.processes()?.is_empty(),
        "the sidecar carries its home"
    );

    match home.start(Arc::new(FakeHost::default()))? {
        Err(StartError::Failed(gone)) => assert!(
            gone.stderr
                .contains("another instance already owns this home"),
            "{gone}"
        ),
        Err(other) => return Err(format!("second instance: {other}").into()),
        Ok(_) => return Err("a second instance started on the same home".into()),
    }

    // `shutdown` closes stdin, and kills only after the grace time.
    let began = Instant::now();
    backend.shutdown();
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "stdin close was not enough"
    );
    assert_eq!(home.processes()?, Vec::<String>::new());

    // The same without the client, so the exit status shows.
    let options: StartOptions = home.options(Arc::new(FakeHost::default()))?;
    let mut child = Command::new(&options.program)
        .args(&options.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    drop(child.stdin.take());
    let status = eventually("exit on stdin close", || child.try_wait().ok().flatten())?;
    assert!(status.success(), "{status}");
    assert_eq!(home.processes()?, Vec::<String>::new());
    Ok(())
}

#[test]
fn shutdown_lets_the_teardown_end_a_script_that_ignores_sigterm() -> TestResult {
    let _machine = common::shared();
    let home = Home::new()?;
    let marker = home.work().join("running");
    let backend = home.start(Arc::new(FakeHost::default()))??;
    let script = backend
        .call(
            bridge::CUSTOM_SCRIPTS_SERVICE_CREATE,
            (scripts::CreateArgs {
                fields: scripts::CustomScriptFields {
                    name: "stubborn".into(),
                    command: format!(
                        "trap '' TERM; : > '{}'; exec /bin/sleep 120",
                        marker.display()
                    ),
                    kind: "script".into(),
                    color: "teal".into(),
                    schedule: Some(scripts::Schedule {
                        cron: "0 0 1 1 *".into(),
                        timezone: "UTC".into(),
                        ..scripts::Schedule::default()
                    }),
                    ..scripts::CustomScriptFields::default()
                },
                ..scripts::CreateArgs::default()
            },),
        )
        .wait_blocking()?;
    let preview = backend
        .call(
            bridge::SCRIPT_RUNS_SERVICE_SCHEDULE_PREVIEW,
            (scriptruns::ScheduleArgs {
                script_id: script.id.clone(),
                ..scriptruns::ScheduleArgs::default()
            },),
        )
        .wait_blocking()?;
    let started = backend
        .call(
            bridge::SCRIPT_RUNS_SERVICE_RUN_SCHEDULE_NOW,
            (scriptruns::ScheduleStartArgs {
                script_id: script.id,
                hash: preview.hash,
                ..scriptruns::ScheduleStartArgs::default()
            },),
        )
        .wait_blocking()?;
    eventually("the script to run", || marker.exists().then_some(()))?;

    backend.shutdown();
    assert_eq!(home.processes()?, Vec::<String>::new());

    let backend = home.start(Arc::new(FakeHost::default()))??;
    let run = backend
        .call(
            bridge::SCRIPT_RUNS_SERVICE_GET,
            (scriptruns::IdArgs { id: started.run_id },),
        )
        .wait_blocking()?;
    assert!(
        run.finished_at.is_some(),
        "the run was recorded: {}",
        run.state
    );
    backend.shutdown();
    Ok(())
}

#[test]
fn streams_carry_an_engine_query_and_a_graph_page() -> TestResult {
    let _machine = common::shared();
    let home = Home::new()?;
    let database = home.work().join("fixture.db");
    fs::write(&database, [])?;
    let repository = home.repository("repo", &["one", "two", "three"])?;
    let backend = home.start(Arc::new(FakeHost::default()))??;

    let connection = backend
        .call(
            bridge::CONNECTIONS_SERVICE_CREATE,
            (connections::Input {
                name: "fixture".into(),
                kind: "sqlite".into(),
                color: "teal".into(),
                mode: "fields".into(),
                database: Some(database.display().to_string()),
                ..connections::Input::default()
            },),
        )
        .wait_blocking()?;
    let id = connection.id;
    backend
        .call(
            bridge::CONNECTIONS_SERVICE_CONNECT,
            (bridge::ConnectionsIdArgs { id: id.clone() },),
        )
        .wait_blocking()?;

    let engine = backend.open_stream(StreamName::Engine)?;
    engine.send(serde_json::to_vec(&json!({
        "kind": "req", "id": 7, "op": "data:execute",
        "payload": {"opId": "00000000-0000-4000-8000-000000000001", "tabId": null, "connectionId": id, "path": "", "statements": [
            "create table t (n integer primary key)",
            "insert into t values (1), (2), (3)",
            "select n from t order by n",
        ]},
    }))?)?;
    let raw = engine.recv_blocking().ok_or("the engine stream closed")?;
    let frame = wire_generated::wire::root_as_frame(&raw)?;
    let failure = frame.error().map(|error| error.message().to_owned());
    assert!(frame.ok() && frame.id() == 7, "{failure:?}");
    let pages = frame
        .payload_as_execute_response()
        .ok_or("no execute response")?
        .pages();
    let rows = pages
        .get(pages.len() - 1)
        .body_as_tabular_page()
        .ok_or("no tabular page")?;
    assert_eq!((rows.row_count(), rows.columns().get(0).name()), (3, "n"));

    let window = "graph-window";
    let opened = backend
        .call(
            bridge::GIT_SERVICE_REPO_OPEN,
            (bridge::GitRepoOpenArgs {
                window_key: window.into(),
                params: gitrpc::RepoOpenParams {
                    path: repository.display().to_string(),
                },
            },),
        )
        .wait_blocking()?;
    let repo_id = opened.repo.ok_or("the repository did not open")?.repo_id;
    let graph = backend.open_stream(StreamName::GitGraph)?;
    graph.send(serde_json::to_vec(&json!({
        "t": "open", "id": 1, "windowKey": window, "params": {"repoId": repo_id}, "credit": 8,
    }))?)?;
    let mut commits = 0;
    loop {
        let message = graph.recv_blocking().ok_or("the graph stream closed")?;
        // A chunk with a blob is 0x00, the header length, the header, then the blob.
        let Some((&0, rest)) = message.split_first() else {
            let header: Json = serde_json::from_slice(&message)?;
            if header["t"] == "end" {
                assert_eq!(header.get("error"), None);
                break;
            }
            continue;
        };
        let (length, rest) = rest.split_first_chunk::<4>().ok_or("short chunk")?;
        let blob = rest
            .get(u32::from_be_bytes(*length) as usize..)
            .ok_or("short chunk")?;
        let chunk = gitwire_generated::gitwire::root_as_frame(blob)?
            .payload_as_packed_commit_chunk()
            .ok_or("no commit chunk")?;
        commits += chunk.to() - chunk.from();
    }
    assert_eq!(commits, 3);
    backend.shutdown();
    Ok(())
}

#[test]
fn host_calls_reach_the_shell_and_windows_close_and_quit() -> TestResult {
    let _machine = common::shared();
    let home = Home::new()?;
    let chosen = home.work().join("chosen.sql").display().to_string();
    let host = Arc::new(FakeHost::default());
    let answer = chosen.clone();
    host.on(hostcall::DIALOG_SAVE_FILE, move |_| {
        Ok(hostcall::PathResult {
            path: answer.clone(),
        })
    });
    host.on(hostcall::CLIPBOARD_TEXT, |_| {
        Ok(hostcall::ClipboardTextResult {
            text: "https://example.test/".into(),
            ok: true,
        })
    });
    let accelerators = Arc::new(Mutex::new(Vec::new()));
    let registered = accelerators.clone();
    host.on(hostcall::SHORTCUT_REGISTER, move |args| {
        registered
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(args.accelerator);
        Ok(hostcall::Empty::default())
    });
    for found in [hostcall::WINDOW_CLOSE, hostcall::WINDOW_RAISE] {
        host.on(found, |_| Ok(hostcall::WindowResult { found: true }));
    }

    let backend = home.start(host.clone())??;
    let events = backend.events();
    let first = opened_windows(&host, 1)?.remove(0);
    report(backend.as_ref(), WindowEvent::OPENED, &first);

    // A click on a note this backend never sent brings a window up.
    backend.report_os(OsEvent {
        event: OsEventKind::NOTIFICATION_CLICK,
        id: "gone".into(),
        ..OsEvent::default()
    });
    eventually("window.raise", || {
        (!calls_of(&host, hostcall::WINDOW_RAISE.name()).is_empty()).then_some(())
    })?;

    let saved = backend
        .call(
            bridge::FILES_SERVICE_CHOOSE_SAVE,
            (bridge::FilesChooseSaveArgs {
                default_name: "query.sql".into(),
            },),
        )
        .wait_blocking()?;
    assert_eq!(saved.file_path.as_deref(), Some(chosen.as_str()));

    backend
        .call(
            bridge::LINK_SERVICE_OPEN_EXTERNAL,
            (bridge::LinkOpenExternalArgs {
                url: "https://example.test/docs".into(),
            },),
        )
        .wait_blocking()?;
    let browser = calls_of(&host, hostcall::BROWSER_OPEN_URL.name());
    assert_eq!(browser[0].args["url"], "https://example.test/docs");

    // A pressed shortcut reads the clipboard and opens the capture popup.
    let accelerator = eventually("shortcut.register", || locked(&accelerators).pop())?;
    backend.report_window(WindowState {
        event: WindowEvent::SHORTCUT,
        accelerator,
        ..WindowState::default()
    });
    let popup = opened_windows(&host, 2)?.remove(1);
    assert_eq!(calls_of(&host, hostcall::CLIPBOARD_TEXT.name()).len(), 1);

    backend
        .call(bridge::WINDOWS_SERVICE_OPEN_NEW, [])
        .wait_blocking()?;
    let second = opened_windows(&host, 3)?.remove(2);
    report(backend.as_ref(), WindowEvent::OPENED, &second);
    report(backend.as_ref(), WindowEvent::CLOSED, &popup);

    // Closing one of two windows: the page is asked to flush, then the window closes.
    let closing = backend.request_close(&second);
    let flush = eventually("the window flush request", || {
        std::iter::from_fn(|| events.try_recv().ok())
            .find(|event| event.channel == channels::WINDOW_FLUSH_BEFORE_CLOSE.name())
    })?;
    assert_eq!(flush.window.as_deref(), Some(second.as_str()));
    let began = Instant::now();
    backend
        .call(
            bridge::LIFECYCLE_SERVICE_WINDOW_FLUSHED,
            (bridge::LifecycleWindowFlushedArgs {
                window_key: second.clone(),
            },),
        )
        .wait_blocking()?;
    assert_eq!(closing.wait_blocking()?.action, CloseAction::CLOSE);
    // Without the acknowledgement the backend waits two seconds.
    assert!(
        began.elapsed() < Duration::from_secs(1),
        "{:?}",
        began.elapsed()
    );
    report(backend.as_ref(), WindowEvent::CLOSED, &second);

    // Quit with one window: it flushes, then the backend tells the shell to exit and ends.
    backend.quit();
    eventually("the quit flush request", || {
        std::iter::from_fn(|| events.try_recv().ok())
            .find(|event| event.channel == channels::APP_FLUSH_BEFORE_CLOSE.name())
    })?;
    backend
        .call(
            bridge::LIFECYCLE_SERVICE_FLUSHED,
            (bridge::LifecycleFlushedArgs { window_key: first },),
        )
        .wait_blocking()?;
    eventually("app.exit", || {
        (!calls_of(&host, hostcall::APP_EXIT.name()).is_empty()).then_some(())
    })?;
    eventually("the sidecar to end", || {
        home.processes().ok()?.is_empty().then_some(())
    })?;
    Ok(())
}

/// The body of a `200` answer to `GET path` on the phone server.
fn get(address: &str, path: &str) -> TestResult<Vec<u8>> {
    let mut connection = TcpStream::connect(address)?;
    connection.set_read_timeout(Some(WAIT))?;
    write!(connection, "GET {path} HTTP/1.0\r\nHost: {address}\r\n\r\n")?;
    let mut answer = Vec::new();
    connection.read_to_end(&mut answer)?;
    let end = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or("no end of headers")?;
    if !answer.starts_with(b"HTTP/1.0 200") {
        let head = String::from_utf8_lossy(&answer[..end]).into_owned();
        return Err(format!("GET {path}: {head}").into());
    }
    Ok(answer.split_off(end + 4))
}

#[test]
fn serves_the_phone_page() -> TestResult {
    let _machine = common::shared();
    let built = crate::common::repo_root()?.join("apps/kira-space/frontend/dist-mobile");
    let page = fs::read(built.join("index.html"))
        .map_err(|error| format!("run `bun run build:mobile` first: {error}"))?;
    let html = String::from_utf8(page.clone())?;
    let asset = html
        .split(['"', '\''])
        .find(|part| part.contains("assets/") && part.ends_with(".js"))
        .ok_or("index.html names no script: is dist-mobile the placeholder?")?
        .trim_start_matches(['.', '/'])
        .to_owned();

    let home = Home::new()?;
    let backend = home.start(Arc::new(FakeHost::default()))??;
    let trusted = backend
        .call(bridge::MOBILE_ACCESS_SERVICE_TRUST_CURRENT_NETWORK, [])
        .wait_blocking()?;
    assert!(trusted.trusted.is_some(), "{trusted:?}");
    // A free port, held by nobody by the time the backend binds it.
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    backend
        .call(
            bridge::MOBILE_ACCESS_SERVICE_SET_PORT,
            (bridge::MobileSetPortArgs { port: port.into() },),
        )
        .wait_blocking()?;
    let status = backend
        .call(
            bridge::MOBILE_ACCESS_SERVICE_SET_ENABLED,
            (bridge::MobileSetEnabledArgs { enabled: true },),
        )
        .wait_blocking()?;
    assert!(status.running, "{status:?}");
    let address = status
        .app_url
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_owned();

    assert_eq!(get(&address, "/")?, page);
    assert_eq!(
        get(&address, &format!("/{asset}"))?,
        fs::read(built.join(&asset))?
    );
    backend.shutdown();
    Ok(())
}
