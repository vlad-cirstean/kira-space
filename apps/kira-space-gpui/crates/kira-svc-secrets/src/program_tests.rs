use std::path::Path;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kira_backend::fake::{Fake, FakeHost};
use kira_service::{Config, Upstream, testkit};
use kira_svc_store::Db;
use kira_svc_store::steps::KIRA;
use kira_svc_store::testkit::fresh;
use kira_wire::door::{KeyRead, StorageKey};
use kira_wire::door_in::DOOR_KEY_READ;
use kira_wire::hostcall::{ConfirmResult, DIALOG_CONFIRM_NEW_KEY};
use kira_wire::{Method, Secret};

use super::*;

/// `DoorKey.Read` as it crosses: its one argument in a list.
const READ: Method<[KeyRead; 1], StorageKey> = Method::new(DOOR_KEY_READ.name());

const SEAL: &str = "INSERT INTO secret_values (scope, owner, name, value, updated_ms) VALUES ('s', 'o', 'n', 'x', 0)";

#[derive(Debug, Default)]
struct Seen {
    /// `(may_create, user_confirmed)` of each read.
    reads: Vec<(bool, bool)>,
    questions: usize,
}

/// One read of a source over a program that answers `first`, and `ok` to a confirmed read.
fn run(sealed: bool, first: &'static str, create: bool) -> (&'static str, Seen) {
    let conn = fresh(KIRA).unwrap();
    if sealed {
        conn.execute(SEAL, []).unwrap();
    }
    let seen = Arc::new(Mutex::new(Seen::default()));
    let program = Fake::new();
    let reads = seen.clone();
    program.on(READ, move |[args]: [KeyRead; 1]| {
        reads
            .lock()
            .unwrap()
            .reads
            .push((args.may_create, args.user_confirmed));
        let state = if args.user_confirmed { "ok" } else { first };
        let key = match state {
            "ok" => Secret(STANDARD.encode([1; KEY_BYTES])),
            _ => Secret::default(),
        };
        Ok(StorageKey {
            state: state.into(),
            key,
        })
    });
    let host = Arc::new(FakeHost::default());
    let questions = seen.clone();
    host.on(DIALOG_CONFIRM_NEW_KEY, move |_| {
        questions.lock().unwrap().questions += 1;
        Ok(ConfirmResult { confirmed: create })
    });
    let (backend, ctx) = testkit::start_with(Config {
        upstream: Some(Upstream::new(program)),
        ..Config::default()
    })
    .unwrap();
    backend.serve_host(host);
    let source = ProgramKeys::new(Path::new("/home"), Db::new(conn));
    let reading = source.read(ctx.clone());
    let answer = testkit::wait(&ctx, reading).unwrap().unwrap();
    backend.shutdown();
    let seen = std::mem::take(&mut *seen.lock().unwrap());
    let named = match answer {
        KeyAnswer::Ok(_) => "ok",
        KeyAnswer::Missing => "missing",
        KeyAnswer::Refused => "refused",
        KeyAnswer::Locked => "locked",
        KeyAnswer::Malformed => "malformed",
        KeyAnswer::Failed => "failed",
    };
    (named, seen)
}

#[test]
fn a_key_may_be_made_only_where_nothing_is_sealed() {
    let (answer, seen) = run(false, "ok", false);
    assert_eq!((answer, seen.questions), ("ok", 0));
    assert_eq!(seen.reads, [(true, false)]);
    let (_, seen) = run(true, "ok", false);
    assert_eq!(seen.reads, [(false, false)]);
}

#[test]
fn only_a_missing_item_is_asked_about() {
    for state in ["refused", "locked", "malformed", "failed"] {
        let (answer, seen) = run(true, state, true);
        assert_eq!((answer, seen.questions), (state, 0));
        assert_eq!(seen.reads.len(), 1, "{state}");
    }
    let (answer, seen) = run(true, "missing", false);
    assert_eq!((answer, seen.questions), ("missing", 1));
    assert_eq!(seen.reads, [(false, false)]);
    let (answer, seen) = run(true, "missing", true);
    assert_eq!((answer, seen.questions), ("ok", 1));
    assert_eq!(seen.reads, [(false, false), (true, true)]);
}
