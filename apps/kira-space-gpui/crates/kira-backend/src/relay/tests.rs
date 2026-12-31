use std::sync::mpsc;

use super::*;
use crate::fake::Fake;
use kira_wire::hostcall::OsEventKind;
use kira_wire::{Method, NoArgs};

const NAMES: Channel<String> = Channel::new("test:names");

fn policy() -> Policy {
    Policy {
        delays: [Duration::from_millis(1); 3],
        ..Policy::default()
    }
}

/// A relay over `first` whose replacements come from `next`, one per start.
fn relay(
    first: &Arc<Fake>,
    exiting: Arc<AtomicBool>,
    mut next: impl FnMut() -> Result<Arc<Fake>, StartError> + Send + 'static,
) -> Relay {
    let first: Arc<dyn Backend> = first.clone();
    Relay::new(first, exiting, policy(), move || {
        next().map(|fake| fake as Arc<dyn Backend>)
    })
    .unwrap()
}

fn refused(reason: &str) -> StartError {
    StartError::Failed(BackendGone {
        reason: reason.into(),
        stderr: String::new(),
    })
}

fn channel(events: &Events) -> Option<String> {
    events.recv_blocking().ok().map(|event| event.channel)
}

fn gone(relay: &Relay) -> String {
    match relay.call_raw("A.call", Json::Null).wait_blocking() {
        Err(CallError::BackendGone(gone)) => gone.reason,
        other => format!("{other:?}"),
    }
}

/// A crash with a call open, the order of events across the swap, and what is said while no
/// backend is there.
#[test]
fn a_crash_brings_a_new_backend_and_keeps_the_order() {
    let (first, second) = (Fake::new(), Fake::new());
    let (starting, started) = mpsc::channel();
    let (go, may_go) = mpsc::channel();
    let next = second.clone();
    let relay = relay(&first, Arc::default(), move || {
        starting.send(()).unwrap();
        may_go.recv().unwrap();
        Ok(next.clone())
    });
    let report = |event| {
        relay.report_window(WindowState {
            event,
            key: "w".into(),
            ..WindowState::default()
        });
    };
    report(WindowEvent::OPENED);
    report(WindowEvent::FOCUSED);
    first.answer_later();
    let open = relay.call_raw("A.write", Json::Null);
    first.publish(NAMES, &"old".to_owned()).unwrap();
    first.exit("killed");
    assert!(matches!(
        open.wait_blocking(),
        Err(CallError::BackendGone(_))
    ));

    started.recv().unwrap();
    let call = relay.call_raw("A.call", Json::Null).wait_blocking();
    assert!(matches!(call, Err(CallError::BackendGone(_))), "{call:?}");
    report(WindowEvent::OPENED);
    relay.quit();
    second.publish(NAMES, &"new".to_owned()).unwrap();
    assert_eq!(second.quits(), 0);
    go.send(()).unwrap();

    let events = relay.events();
    assert_eq!(channel(&events).as_deref(), Some(NAMES.name()));
    assert_eq!(channel(&events).as_deref(), Some(RESTARTED.name()));
    let said: Vec<_> = std::iter::repeat_with(|| channel(&events))
        .take(3)
        .collect();
    for name in [REOPENED.name(), QUIT_HELD.name(), NAMES.name()] {
        assert!(said.contains(&Some(name.into())), "{said:?}");
    }
    let heard: Vec<_> = second.windows().into_iter().map(|w| w.event).collect();
    assert_eq!(heard, [WindowEvent::OPENED, WindowEvent::FOCUSED]);
    // The app quits once the new backend knows what is unsaved.
    assert_eq!(second.quits(), 0);
    assert!(second.calls().is_empty(), "nothing is sent twice");
}

/// The backend is dead and the relay has not yet seen its events close.
#[test]
fn what_is_said_to_a_dead_backend_waits_for_the_next() {
    let (first, second) = (Fake::new(), Fake::new());
    let (go, may_go) = mpsc::channel();
    let next = second.clone();
    let relay = relay(&first, Arc::default(), move || {
        may_go.recv().unwrap();
        Ok(next.clone())
    });
    first.exit("killed");
    relay.quit();
    relay.report_window(WindowState {
        event: WindowEvent::SHOWN,
        key: "w".into(),
        ..WindowState::default()
    });
    relay.report_os(OsEvent {
        event: OsEventKind::REOPEN,
        ..OsEvent::default()
    });
    go.send(()).unwrap();

    let events = relay.events();
    assert_eq!(channel(&events).as_deref(), Some(RESTARTED.name()));
    assert_eq!(channel(&events).as_deref(), Some(QUIT_HELD.name()));
    assert_eq!(first.quits(), 0);
    assert_eq!(second.windows().len(), 1);
    assert_eq!(second.os_events().len(), 1);
}

#[test]
fn an_end_the_backend_asked_for_is_no_crash() {
    let first = Fake::new();
    let exiting = Arc::new(AtomicBool::new(false));
    let relay = relay(&first, exiting.clone(), || panic!("no restart"));
    exiting.store(true, Ordering::SeqCst);
    first.exit("done");
    assert_eq!(channel(&relay.events()), None);
}

#[test]
fn the_third_crash_ends_the_relay() {
    let first = Fake::new();
    // Each replacement is dead on arrival, as one that crashes while starting.
    let relay = relay(&first, Arc::default(), || {
        let next = Fake::new();
        next.exit("crashed again");
        Ok(next)
    });
    first.exit("crashed");
    let events = relay.events();
    let restarts = std::iter::from_fn(|| channel(&events)).count();
    assert_eq!(restarts, 2);
    assert_eq!(gone(&relay), "crashed again");
}

#[test]
fn three_failed_starts_end_the_relay_and_a_mismatch_at_once() {
    for (mismatch, starts) in [(false, 3), (true, 1)] {
        let first = Fake::new();
        let (tried, tries) = mpsc::channel();
        let relay = relay(&first, Arc::default(), move || {
            tried.send(()).unwrap();
            Err(if mismatch {
                StartError::Mismatch {
                    protocol: 0,
                    schema: String::new(),
                    stderr: String::new(),
                }
            } else {
                refused("no start")
            })
        });
        first.exit("crashed");
        assert_eq!(channel(&relay.events()), None);
        assert_eq!(tries.try_iter().count(), starts);
        assert!(gone(&relay).contains(if mismatch { "protocol" } else { "no start" }));
    }
}

/// The fake answers at once, ahead of the relay's own copy of the event.
#[test]
fn an_event_sent_before_a_result_is_queued_before_it() {
    let first = Fake::new();
    let fake = first.clone();
    first.on(Method::<NoArgs, ()>::new("A.tell"), move |_| {
        fake.publish(NAMES, &"before".to_owned()).unwrap();
        Ok(())
    });
    let relay = relay(&first, Arc::default(), || Err(refused("unused")));
    let events = relay.events();
    for _ in 0..2_000 {
        relay
            .call_raw("A.tell", Json::Array(Vec::new()))
            .wait_blocking()
            .unwrap();
        assert!(events.try_recv().is_ok());
    }
}
