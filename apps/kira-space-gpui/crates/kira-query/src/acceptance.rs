//! The cache on GPUI's test dispatcher, over `Fake`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::TestAppContext;
use kira_backend::fake::Fake;
use kira_backend::message::{Event, WireError};
use kira_backend::{Backend, CallError};
use kira_wire::{Channel, Json, Method, channels};
use serde_json::json;

use crate::client::{self, Client, Keep};
use crate::hub;
use crate::hydrate::{Hydrated, hydrate};
use crate::key::{Key, Prefix};
use crate::mutate::{Mutation, Optimistic, Write};
use crate::query::Query;

const GET: Method<(String,), String> = Method::new("TestSvc.Get");
const OTHER: Method<(String,), String> = Method::new("TestSvc.Other");
const ELSEWHERE: Method<(String,), String> = Method::new("ElseSvc.Get");
const SAVE: Method<(String,), String> = Method::new("TestSvc.Save");
const SNAPSHOT: Method<(), String> = Method::new("TestSvc.Snapshot");
const PUSHED: Channel<String> = Channel::new("test:pushed");

fn key(method: Method<(String,), String>, id: &str) -> Key<(String,), String> {
    Key::new(method, &(id.to_owned(),)).expect("key")
}

fn setup(backlog: usize, cx: &mut TestAppContext) -> Arc<Fake> {
    let fake = Fake::new();
    let backend: Arc<dyn Backend> = fake.clone();
    cx.update(|cx| {
        client::install(backend, cx);
        hub::install_limited(fake.events(), backlog, cx);
    });
    fake
}

fn answer_with(fake: &Fake, method: Method<(String,), String>, text: &'static str) {
    fake.on(method, move |(id,): (String,)| Ok(format!("{text}:{id}")));
}

fn query(k: &Key<(String,), String>, keep: Keep, cx: &mut TestAppContext) -> Query<String> {
    cx.update(|cx| Query::new(k, keep, cx))
}

fn data(q: &Query<String>, cx: &TestAppContext) -> Option<String> {
    cx.read(|cx| q.state(cx).data.cloned())
}

fn calls(fake: &Fake, method: &str) -> usize {
    fake.calls()
        .iter()
        .filter(|call| call.method == method)
        .count()
}

fn open_all(fake: &Fake, text: &str) {
    for id in fake.open_calls() {
        fake.answer(id, Ok(json!(text)));
    }
}

/// Two views on one key, the call still unanswered.
fn two_views(cx: &mut TestAppContext) -> (Arc<Fake>, Query<String>, Query<String>) {
    let fake = setup(4096, cx);
    fake.answer_later();
    let k = key(GET, "a");
    let views = (query(&k, Keep::Idle, cx), query(&k, Keep::Idle, cx));
    cx.run_until_parked();
    (fake, views.0, views.1)
}

#[gpui::test]
fn two_views_share_one_call(cx: &mut TestAppContext) {
    let (fake, first, second) = two_views(cx);
    assert_eq!(fake.take_calls().len(), 1);
    open_all(&fake, "x");
    cx.run_until_parked();
    assert_eq!(data(&first, cx).as_deref(), Some("x"));
    assert_eq!(data(&second, cx).as_deref(), Some("x"));
}

#[gpui::test]
fn last_view_gone_cancels_and_first_gone_does_not(cx: &mut TestAppContext) {
    let (fake, first, second) = two_views(cx);
    drop(first);
    cx.run_until_parked();
    assert!(fake.take_cancelled().is_empty());
    drop(second);
    cx.run_until_parked();
    assert_eq!(fake.take_cancelled().len(), 1);
}

#[gpui::test]
fn invalidate_during_a_call_discards_the_old_answer(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    fake.answer_later();
    let k = key(GET, "a");
    let q = query(&k, Keep::Idle, cx);
    cx.run_until_parked();
    let old = fake.open_calls();
    cx.update(|cx| client::invalidate(&Prefix::method(GET), cx));
    cx.run_until_parked();
    for id in &old {
        fake.answer(*id, Ok(json!("old")));
    }
    open_all(&fake, "new");
    cx.run_until_parked();
    assert_eq!(data(&q, cx).as_deref(), Some("new"));
}

#[gpui::test]
fn a_prefix_hits_only_its_keys(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    answer_with(&fake, GET, "g");
    answer_with(&fake, OTHER, "o");
    answer_with(&fake, ELSEWHERE, "e");
    let held = [
        query(&key(GET, "a"), Keep::Idle, cx),
        query(&key(GET, "b"), Keep::Idle, cx),
        query(&key(OTHER, "a"), Keep::Idle, cx),
        query(&key(ELSEWHERE, "a"), Keep::Idle, cx),
    ];
    cx.run_until_parked();
    cx.update(|cx| client::invalidate(&Prefix::method(GET), cx));
    cx.run_until_parked();
    assert_eq!(calls(&fake, "TestSvc.Get"), 4);
    assert_eq!(calls(&fake, "TestSvc.Other"), 1);
    cx.update(|cx| client::invalidate(&Prefix::service("TestSvc"), cx));
    cx.run_until_parked();
    assert_eq!(calls(&fake, "TestSvc.Get"), 6);
    assert_eq!(calls(&fake, "TestSvc.Other"), 2);
    assert_eq!(calls(&fake, "ElseSvc.Get"), 1);
    drop(held);
}

/// A held write showing "optimistic" over the cached "base:a".
fn optimistic_write(
    cx: &mut TestAppContext,
) -> (Arc<Fake>, Key<(String,), String>, Query<String>, Mutation) {
    let fake = setup(4096, cx);
    answer_with(&fake, GET, "base");
    fake.hold(SAVE);
    let k = key(GET, "a");
    let q = query(&k, Keep::Idle, cx);
    cx.run_until_parked();
    let mutation = cx.update(Mutation::new);
    let started = cx.update(|cx| {
        mutation.run_optimistic(
            SAVE,
            ("v".into(),),
            Optimistic::new(&k, "optimistic".to_owned()),
            Write::default(),
            |_, _| {},
            cx,
        )
    });
    assert!(started);
    (fake, k, q, mutation)
}

#[gpui::test]
fn a_failed_write_restores_the_value(cx: &mut TestAppContext) {
    let (fake, _, q, mutation) = optimistic_write(cx);
    cx.run_until_parked();
    assert_eq!(data(&q, cx).as_deref(), Some("optimistic"));
    assert!(cx.read(|cx| mutation.status(cx).pending()));
    fake.exit("write failed");
    cx.run_until_parked();
    assert_eq!(data(&q, cx).as_deref(), Some("base:a"));
    assert!(cx.read(|cx| mutation.status(cx).error.is_some()));
}

#[gpui::test]
fn rollback_is_skipped_after_a_newer_write(cx: &mut TestAppContext) {
    let (fake, k, q, _mutation) = optimistic_write(cx);
    cx.run_until_parked();
    cx.update(|cx| {
        cx.global::<Client>()
            .swr
            .set::<_, String, CallError>(k.segments(), "newer".to_owned());
    });
    cx.run_until_parked();
    fake.exit("write failed");
    cx.run_until_parked();
    assert_eq!(data(&q, cx).as_deref(), Some("newer"));
}

#[gpui::test]
fn two_writes_refetch_once(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    answer_with(&fake, GET, "g");
    fake.answer_later();
    let k = key(GET, "a");
    let q = query(&k, Keep::Idle, cx);
    cx.run_until_parked();
    assert_eq!(calls(&fake, "TestSvc.Get"), 1);
    let mutation = cx.update(Mutation::new);
    let write = || Write {
        overlap: true,
        ..Write::default()
    };
    let done = Rc::new(RefCell::new(0));
    for text in ["one", "two"] {
        let done = done.clone();
        let started = cx.update(|cx| {
            mutation.run_optimistic(
                SAVE,
                (text.into(),),
                Optimistic::new(&k, text.to_owned()),
                write(),
                move |_, _| *done.borrow_mut() += 1,
                cx,
            )
        });
        assert!(started);
    }
    cx.run_until_parked();
    open_all(&fake, "saved");
    cx.run_until_parked();
    assert_eq!(*done.borrow(), 2);
    assert_eq!(calls(&fake, "TestSvc.Get"), 2);
    drop(q);
}

#[gpui::test]
fn a_second_write_is_refused_while_one_is_pending(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    fake.answer_later();
    let mutation = cx.update(Mutation::new);
    let results = Rc::new(RefCell::new(Vec::new()));
    let run = |cx: &mut TestAppContext, overlap: bool| {
        let results = results.clone();
        cx.update(|cx| {
            mutation.run(
                SAVE,
                ("v".into(),),
                Write {
                    overlap,
                    ..Write::default()
                },
                move |result, _| results.borrow_mut().push(result),
                cx,
            )
        })
    };
    assert!(run(cx, false));
    cx.run_until_parked();
    assert!(!run(cx, false));
    assert!(run(cx, true));
    cx.run_until_parked();
    assert!(cx.read(|cx| mutation.status(cx).pending()));
    let ids = fake.open_calls();
    let refused = WireError {
        code: "E_X".into(),
        ..WireError::default()
    };
    fake.answer(ids[0], Err(refused));
    cx.run_until_parked();
    fake.answer(ids[1], Ok(json!("saved")));
    cx.run_until_parked();
    assert!(!cx.read(|cx| mutation.status(cx).pending()));
    assert!(
        cx.read(|cx| mutation.status(cx).error.is_some()),
        "the later success keeps the earlier failure"
    );
    assert_eq!(results.borrow().len(), 2);
}

#[gpui::test]
fn a_write_marks_its_keys_stale(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    answer_with(&fake, GET, "g");
    answer_with(&fake, SAVE, "s");
    let q = query(&key(GET, "a"), Keep::Idle, cx);
    cx.run_until_parked();
    let mutation = cx.update(Mutation::new);
    cx.update(|cx| {
        mutation.run(
            SAVE,
            ("v".into(),),
            Write {
                invalidate: vec![Prefix::method(GET)],
                ..Write::default()
            },
            |_, _| {},
            cx,
        )
    });
    cx.run_until_parked();
    assert_eq!(calls(&fake, "TestSvc.Get"), 2);
    drop(q);
}

#[gpui::test]
fn an_error_keeps_the_old_data(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    let fail = Arc::new(AtomicBool::new(false));
    let flag = fail.clone();
    fake.on(GET, move |(id,): (String,)| {
        if flag.load(Ordering::SeqCst) {
            Err(kira_backend::message::WireError {
                code: "E_FAIL".into(),
                message: "no".into(),
                details: None,
            })
        } else {
            Ok(format!("v1:{id}"))
        }
    });
    let q = query(&key(GET, "a"), Keep::Idle, cx);
    cx.run_until_parked();
    fail.store(true, Ordering::SeqCst);
    cx.update(|cx| client::invalidate(&Prefix::method(GET), cx));
    cx.run_until_parked();
    cx.read(|cx| {
        let state = q.state(cx);
        assert_eq!(state.data.map(String::as_str), Some("v1:a"));
        assert!(state.error.is_some());
    });
}

#[gpui::test]
fn an_idle_entry_goes_after_five_minutes(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    answer_with(&fake, GET, "g");
    let k = key(GET, "a");
    let q = query(&k, Keep::Idle, cx);
    cx.run_until_parked();
    drop(q);
    let present = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            cx.global::<Client>()
                .swr
                .peek::<_, String, CallError>(k.segments())
                .is_some()
        })
    };
    cx.executor().advance_clock(Duration::from_secs(4 * 60));
    cx.run_until_parked();
    assert!(present(cx));
    cx.executor().advance_clock(Duration::from_secs(61));
    cx.run_until_parked();
    assert!(!present(cx));
}

fn hydrated(cx: &mut TestAppContext) -> Hydrated<String> {
    cx.update(|cx| hydrate(PUSHED, SNAPSHOT, (), cx))
}

fn value(h: &Hydrated<String>, cx: &TestAppContext) -> Option<String> {
    cx.read(|cx| h.state(cx).value.clone())
}

fn push(fake: &Fake, text: &str) {
    assert!(fake.publish(PUSHED, &text.to_owned()).is_ok());
}

#[gpui::test]
fn an_event_before_the_snapshot_wins(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    fake.answer_later();
    let h = hydrated(cx);
    cx.run_until_parked();
    push(&fake, "pushed");
    cx.run_until_parked();
    open_all(&fake, "snapshot");
    cx.run_until_parked();
    assert_eq!(value(&h, cx).as_deref(), Some("pushed"));
}

#[gpui::test]
fn a_snapshot_then_events_follow(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    fake.on(SNAPSHOT, |()| Ok("snapshot".to_owned()));
    let h = hydrated(cx);
    cx.run_until_parked();
    assert_eq!(value(&h, cx).as_deref(), Some("snapshot"));
    push(&fake, "next");
    cx.run_until_parked();
    assert_eq!(value(&h, cx).as_deref(), Some("next"));
    drop(h);
    push(&fake, "unseen");
    cx.run_until_parked();
}

#[gpui::test]
fn a_hidden_window_misses_nothing(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    answer_with(&fake, GET, "g");
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    let _sub = cx.update(|cx| {
        hub::subscribe(PUSHED, cx, move |push, _| {
            log.borrow_mut().push((push.window, push.payload.ok()));
        })
    });
    let k = Key::new(
        Method::<(String,), String>::new("SettingsService.GetAll"),
        &("a".to_owned(),),
    )
    .expect("key");
    fake.on(
        Method::<(String,), String>::new("SettingsService.GetAll"),
        |(id,)| Ok(id),
    );
    let q = query(&k, Keep::WhileOpen, cx);
    cx.run_until_parked();
    drop(q);
    fake.emit(Event {
        channel: channels::SETTINGS_CHANGED.name().into(),
        window: Some("hidden".into()),
        focused: false,
        payload: Json::Null,
    });
    fake.emit(Event {
        channel: PUSHED.name().into(),
        window: Some("hidden".into()),
        focused: false,
        payload: json!("while hidden"),
    });
    cx.run_until_parked();
    assert_eq!(
        *seen.borrow(),
        [(Some("hidden".to_owned()), Some("while hidden".to_owned()))]
    );
    let again = query(&k, Keep::WhileOpen, cx);
    cx.run_until_parked();
    assert_eq!(calls(&fake, "SettingsService.GetAll"), 2);
    drop(again);
}

#[gpui::test]
fn lost_events_mean_a_snapshot_again(cx: &mut TestAppContext) {
    let fake = setup(2, cx);
    fake.on(SNAPSHOT, |()| Ok("snapshot".to_owned()));
    answer_with(&fake, GET, "g");
    let h = hydrated(cx);
    let q = query(&key(GET, "a"), Keep::Idle, cx);
    cx.run_until_parked();
    assert_eq!(calls(&fake, "TestSvc.Snapshot"), 1);
    assert_eq!(calls(&fake, "TestSvc.Get"), 1);
    for n in 0..10 {
        push(&fake, &n.to_string());
    }
    cx.run_until_parked();
    assert_eq!(calls(&fake, "TestSvc.Snapshot"), 2);
    assert_eq!(calls(&fake, "TestSvc.Get"), 2);
    drop((h, q));
}

#[gpui::test]
fn an_unreadable_event_is_not_covered_by_an_older_snapshot(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    fake.answer_later();
    let h = hydrated(cx);
    cx.run_until_parked();
    let first = fake.open_calls();
    fake.emit(Event {
        channel: PUSHED.name().into(),
        window: None,
        focused: false,
        payload: json!(5),
    });
    cx.run_until_parked();
    fake.answer(first[0], Ok(json!("older")));
    cx.run_until_parked();
    assert_eq!(value(&h, cx), None);
    open_all(&fake, "read again");
    cx.run_until_parked();
    assert_eq!(value(&h, cx).as_deref(), Some("read again"));
}

#[gpui::test]
fn a_gone_backend_shows_its_error_in_every_open_query(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    answer_with(&fake, GET, "g");
    fake.on(SNAPSHOT, |()| Ok("snapshot".to_owned()));
    let q = query(&key(GET, "a"), Keep::Idle, cx);
    let h = hydrated(cx);
    cx.run_until_parked();
    fake.exit("died");
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(matches!(q.state(cx).error, Some(CallError::BackendGone(_))));
        assert!(matches!(h.state(cx).error, Some(CallError::BackendGone(_))));
    });
}

#[gpui::test]
fn a_refused_snapshot_ends_ready_at_once_with_its_error(cx: &mut TestAppContext) {
    let fake = setup(4096, cx);
    fake.on(SNAPSHOT, |()| -> Result<String, WireError> {
        Err(WireError {
            code: "E_DENIED".into(),
            message: "denied".into(),
            details: None,
        })
    });
    let h = hydrated(cx);
    let outcome = Rc::new(RefCell::new(None));
    let seen = outcome.clone();
    let ready = cx.update(|cx| h.ready(cx));
    cx.update(|cx| {
        cx.spawn(async move |_| *seen.borrow_mut() = Some(ready.await))
            .detach();
    });
    cx.run_until_parked();
    let outcome = outcome.borrow_mut().take().expect("ready ended");
    assert_eq!(outcome.unwrap_err().to_string(), "E_DENIED: denied");
}

#[gpui::test]
fn a_key_never_prints_its_arguments(_cx: &mut TestAppContext) {
    let k = key(GET, "hunter2");
    assert_eq!(format!("{k:?}"), "Key(TestSvc.Get)");
}
