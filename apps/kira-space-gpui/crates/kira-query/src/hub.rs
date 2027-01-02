//! The only reader of `Backend::events`: clones of the receiver share one queue, so a second reader
//! would steal events. Handlers run on the foreground thread, in arrival order.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription,
};
use kira_backend::message::{Event, Events};
use kira_backend::relay::{DATA_LOST, DATA_RESTARTED, RESTARTED};
use kira_backend::{BackendGone, CallError};
use kira_wire::{Channel, DATA_SERVICES};
use serde::de::DeserializeOwned;

use crate::channels;
use crate::client::{self, Client};
use crate::key::Prefix;

/// Events waiting behind a stalled foreground thread past this many are dropped.
const BACKLOG: usize = 4096;

/// How long queued events are handled before the window gets a turn.
const SLICE: Duration = Duration::from_millis(8);

struct Hub;

impl EventEmitter<Event> for Hub {}

impl EventEmitter<Signal> for Hub {}

struct HubHandle(Entity<Hub>);

impl Global for HubHandle {}

/// What a subscriber of whole-state events must act on besides the events.
#[derive(Clone, Debug)]
pub(crate) enum Signal {
    /// Events were dropped: read the state again.
    Resync,
    /// The backend ended.
    Gone(BackendGone),
}

/// One push event of a channel.
pub struct Push<T> {
    /// The window the event is for, when it is for one.
    pub window: Option<String>,
    /// Set when the event is for the focused window only.
    pub focused: bool,
    pub payload: Result<T, serde_json::Error>,
    /// The value as sent when it was refused, so an id in it can still be read.
    pub refused: Option<kira_wire::Json>,
}

impl<T> Push<T> {
    /// Whether the window `handle`, known to the backend as `key`, takes this event. With no
    /// window named it is the active one's, and with none active a sole window's.
    pub fn reaches(&self, key: &str, handle: AnyWindowHandle, cx: &App) -> bool {
        match &self.window {
            Some(window) => window == key,
            None => cx
                .active_window()
                .map_or_else(|| cx.windows().len() == 1, |active| active == handle),
        }
    }
}

/// Starts reading `events`. Once, before the first subscriber.
pub fn install(events: Events, cx: &mut App) {
    install_limited(events, BACKLOG, cx);
}

pub(crate) fn install_limited(events: Events, backlog: usize, cx: &mut App) {
    let hub = cx.new(|_| Hub);
    let weak = hub.downgrade();
    cx.spawn(async move |cx| {
        let clock = cx.background_executor().clone();
        let mut since = clock.now();
        loop {
            // A queue that never empties, as under a flood of output, never waits in `recv`. Only
            // that gives up a turn, and before taking: an event after a wait is never held.
            let waits = events.is_empty();
            if !waits && clock.now().saturating_duration_since(since) >= SLICE {
                cx.background_executor()
                    .timer(Duration::from_millis(1))
                    .await;
                since = clock.now();
            }
            let Ok(event) = events.recv().await else {
                break;
            };
            if waits {
                since = clock.now();
            }
            // Dropping the backlog loses pushes, so every cached answer is read again and every
            // snapshot holder is told.
            let lagged = events.len() > backlog;
            // A restart is news no later read brings back, so it outlives the backlog.
            let mut kept = Vec::new();
            if lagged {
                while let Ok(dropped) = events.try_recv() {
                    if is_restart(&dropped) {
                        kept.push(dropped);
                    }
                }
            }
            let delivered = weak.update(cx, |_, cx| {
                for event in std::iter::once(event).chain(kept) {
                    channels::renew(&event, cx);
                    renew_data(&event, cx);
                    cx.emit(event);
                }
                if lagged {
                    read_again(cx);
                }
            });
            if delivered.is_err() {
                return;
            }
        }
        let backend = cx.update(|cx| {
            cx.try_global::<Client>()
                .map(|client| client.backend.clone())
        });
        let gone = match backend {
            Some(backend) => match backend
                .call_raw("AppService.Info", kira_wire::Json::Array(Vec::new()))
                .await
            {
                Err(CallError::BackendGone(gone)) => gone,
                _ => closed(),
            },
            None => closed(),
        };
        weak.update(cx, |_, cx| {
            client::invalidate_all(cx);
            cx.emit(Signal::Gone(gone));
        })
        .ok();
    })
    .detach();
    cx.set_global(HubHandle(hub));
}

fn read_again(cx: &mut Context<Hub>) {
    client::invalidate_all(cx);
    cx.emit(Signal::Resync);
}

fn is_restart(event: &Event) -> bool {
    [RESTARTED, DATA_RESTARTED, DATA_LOST]
        .iter()
        .any(|channel| event.channel == channel.name())
}

/// What the data program answered is stale once it was replaced or is gone.
fn renew_data(event: &Event, cx: &App) {
    if event.channel == DATA_RESTARTED.name() || event.channel == DATA_LOST.name() {
        for service in DATA_SERVICES {
            client::invalidate(&Prefix::service(service), cx);
        }
    }
}

/// Gives the subscribers of `channel` an event made in the app, for the active window.
pub fn push_local(channel: Channel<()>, cx: &mut App) {
    let hub = cx.global::<HubHandle>().0.clone();
    hub.update(cx, |_, cx| {
        cx.emit(Event {
            channel: channel.name().to_owned(),
            window: None,
            focused: true,
            payload: kira_wire::Json::Null,
        });
    });
}

fn closed() -> BackendGone {
    BackendGone {
        reason: "the event stream closed".into(),
        stderr: String::new(),
    }
}

/// Calls `handler` for each event of `channel` until the subscription drops.
pub fn subscribe<T: DeserializeOwned + 'static>(
    channel: Channel<T>,
    cx: &mut App,
    mut handler: impl FnMut(Push<T>, &mut App) + 'static,
) -> Subscription {
    let hub = cx.global::<HubHandle>().0.clone();
    cx.subscribe(&hub, move |_, event: &Event, cx| {
        if event.channel == channel.name() {
            let payload = kira_wire::decode(event.payload.clone());
            let refused = payload.as_ref().err().map(|error| {
                // Most handlers drop a refused event. `kira_core::log` is above this crate.
                eprintln!("warn [events] {} refused: {error}", channel.name());
                event.payload.clone()
            });
            let push = Push {
                window: event.window.clone(),
                focused: event.focused,
                payload,
                refused,
            };
            handler(push, cx);
        }
    })
}

/// Calls `handler` when events were dropped, so state that only events feed must be read again.
pub fn on_resync(cx: &mut App, mut handler: impl FnMut(&mut App) + 'static) -> Subscription {
    on_signal(cx, move |signal, cx| {
        if matches!(signal, Signal::Resync) {
            handler(cx);
        }
    })
}

/// Calls `handler` once the backend was replaced, before the resync that follows: what the old
/// one held is gone. A plain resync leaves it alive.
pub fn on_restart(cx: &mut App, mut handler: impl FnMut(&mut App) + 'static) -> Subscription {
    subscribe(RESTARTED, cx, move |_, cx| handler(cx))
}

/// Calls `handler` once the data program was replaced or given up: what it held is gone.
pub fn on_data_dropped(cx: &mut App, handler: impl FnMut(&mut App) + 'static) -> Subscription {
    let handler = Rc::new(RefCell::new(handler));
    let again = handler.clone();
    Subscription::join(
        subscribe(DATA_RESTARTED, cx, move |_, cx| (handler.borrow_mut())(cx)),
        subscribe(DATA_LOST, cx, move |_, cx| (again.borrow_mut())(cx)),
    )
}

/// Calls `handler` once the backend ended, with why.
pub fn on_gone(
    cx: &mut App,
    mut handler: impl FnMut(&BackendGone, &mut App) + 'static,
) -> Subscription {
    on_signal(cx, move |signal, cx| {
        if let Signal::Gone(gone) = signal {
            handler(gone, cx);
        }
    })
}

pub(crate) fn on_signal(
    cx: &mut App,
    mut handler: impl FnMut(&Signal, &mut App) + 'static,
) -> Subscription {
    let hub = cx.global::<HubHandle>().0.clone();
    cx.subscribe(&hub, move |_, signal: &Signal, cx| handler(signal, cx))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui::TestAppContext;
    use kira_backend::Backend as _;
    use kira_backend::fake::Fake;
    use kira_backend::relay::RESTARTED;
    use kira_wire::Channel;

    const NAMES: Channel<String> = Channel::new("test:names");
    const OTHER: Channel<String> = Channel::new("test:other");

    #[gpui::test]
    fn a_subscriber_gets_its_channel_in_order(cx: &mut TestAppContext) {
        let fake = Fake::new();
        let got = Rc::new(RefCell::new(Vec::new()));
        let seen = got.clone();
        let subscription = cx.update(|cx| {
            super::install(fake.events(), cx);
            super::subscribe(NAMES, cx, move |push, _| {
                seen.borrow_mut().extend(push.payload);
            })
        });
        for (channel, name) in [(NAMES, "a"), (OTHER, "x"), (NAMES, "b")] {
            assert!(fake.publish(channel, &name.to_owned()).is_ok());
        }
        cx.run_until_parked();
        assert_eq!(*got.borrow(), ["a", "b"]);
        drop(subscription);
        assert!(fake.publish(NAMES, &"c".to_owned()).is_ok());
        cx.run_until_parked();
        assert_eq!(got.borrow().len(), 2);
    }

    #[gpui::test]
    fn an_event_after_idle_time_is_not_held(cx: &mut TestAppContext) {
        let fake = Fake::new();
        let got = Rc::new(Cell::new(0));
        let seen = got.clone();
        let _subscription = cx.update(|cx| {
            super::install(fake.events(), cx);
            super::subscribe(NAMES, cx, move |_, _| seen.set(seen.get() + 1))
        });
        cx.run_until_parked();
        cx.executor().advance_clock(super::SLICE + super::SLICE);
        assert!(fake.publish(NAMES, &"a".to_owned()).is_ok());
        cx.run_until_parked();
        assert_eq!(got.get(), 1);
    }

    #[gpui::test]
    fn a_restart_outlives_a_dropped_backlog(cx: &mut TestAppContext) {
        let fake = Fake::new();
        let restarts = Rc::new(Cell::new(0));
        let seen = restarts.clone();
        let _subscription = cx.update(|cx| {
            super::install_limited(fake.events(), 1, cx);
            super::subscribe(RESTARTED, cx, move |_, _| seen.set(seen.get() + 1))
        });
        for _ in 0..3 {
            assert!(fake.publish(NAMES, &"a".to_owned()).is_ok());
        }
        assert!(fake.publish(RESTARTED, &()).is_ok());
        cx.run_until_parked();
        assert_eq!(restarts.get(), 1);
    }
}
