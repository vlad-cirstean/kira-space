//! The only reader of `Backend::events`: clones of the receiver share one queue, so a second reader
//! would steal events. Handlers run on the foreground thread, in arrival order.

use gpui::{App, AppContext as _, Entity, EventEmitter, Global, Subscription};
use kira_backend::message::{Event, Events};
use kira_wire::Channel;
use serde::de::DeserializeOwned;

struct Hub;

impl EventEmitter<Event> for Hub {}

struct HubHandle(Entity<Hub>);

impl Global for HubHandle {}

/// One push event of a channel.
pub struct Push<T> {
    /// The window the event is for, when it is for one.
    pub window: Option<String>,
    /// Set when the event is for the focused window only.
    pub focused: bool,
    pub payload: Result<T, serde_json::Error>,
}

/// Starts reading `events`. Once, before the first subscriber.
pub fn install(events: Events, cx: &mut App) {
    let hub = cx.new(|_| Hub);
    let weak = hub.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(event) = events.recv().await {
            if weak.update(cx, |_, cx| cx.emit(event)).is_err() {
                break;
            }
        }
    })
    .detach();
    cx.set_global(HubHandle(hub));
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
            let push = Push {
                window: event.window.clone(),
                focused: event.focused,
                payload: kira_wire::decode(event.payload.clone()),
            };
            handler(push, cx);
        }
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::TestAppContext;
    use kira_backend::Backend as _;
    use kira_backend::fake::Fake;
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
}
