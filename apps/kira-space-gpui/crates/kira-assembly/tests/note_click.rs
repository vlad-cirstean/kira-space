//! A click on a desktop note, as the app reports it with the note's id only.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use kira_assembly::{KeyPlace, Options, Seams, open, start};
use kira_backend::fake::FakeHost;
use kira_backend::testkit::TestResult;
use kira_wire::bridge::PROMPTS_SERVICE_RAISE;
use kira_wire::hostcall::{
    Empty, NOTIFY_SHOW, OsEvent, OsEventKind, WINDOW_OPEN, WINDOW_RAISE, WindowResult,
};
use kira_wire::prompts::{Kind, RaiseArgs};
use serde as _;
use serde_json as _;

const WAIT: Duration = Duration::from_secs(20);

#[test]
fn a_clicked_note_reveals_its_prompt_and_an_unknown_one_raises_a_window() -> TestResult {
    let home = tempfile::tempdir()?;
    let seams = Seams {
        // Never the system's store.
        keyring: KeyPlace::Program,
        ..Seams::default()
    };
    let opened = open(home.path(), "0.0.0", &seams)?;
    let backend = start(Options {
        seams,
        ..Options::new(opened)
    })?;
    let (open_told, opens) = mpsc::channel();
    let (raise_told, raises) = mpsc::channel();
    let (show_told, shows) = mpsc::channel();
    let host = Arc::new(FakeHost::default());
    host.on(WINDOW_OPEN, move |args| {
        open_told.send(args.record.key).ok();
        Ok(Empty {})
    });
    host.on(WINDOW_RAISE, move |args| {
        raise_told.send(args.key).ok();
        Ok(WindowResult { found: true })
    });
    host.on(NOTIFY_SHOW, move |note| {
        show_told.send(note.id).ok();
        Ok(Empty {})
    });
    backend.serve_host(host);
    let window = opens.recv_timeout(WAIT)?;
    let events = backend.events();
    let click = |id: &str| {
        backend.report_os(OsEvent {
            event: OsEventKind::NOTIFICATION_CLICK,
            id: id.to_owned(),
            ..OsEvent::default()
        });
    };

    let args = RaiseArgs {
        kind: Kind::UPDATE,
        r#ref: "2.0.0".to_owned(),
    };
    backend
        .call(PROMPTS_SERVICE_RAISE, (args,))
        .wait_blocking()?;
    let note = shows.recv_timeout(WAIT)?;
    click(&note);
    assert_eq!(raises.recv_timeout(WAIT)?, window);
    loop {
        let event = events.recv_blocking()?;
        if event.channel == "kira:prompts:reveal" {
            assert_eq!(event.window.as_deref(), Some(window.as_str()));
            break;
        }
    }

    click("a note of an earlier run");
    assert_eq!(raises.recv_timeout(WAIT)?, window);
    backend.shutdown();
    Ok(())
}
