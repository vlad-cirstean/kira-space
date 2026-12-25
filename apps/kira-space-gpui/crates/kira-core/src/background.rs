//! Background work that a test host can hold, so the pending state it covers stays on screen.

use std::future::Future;

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, Global, Task};

/// Closed when dropped: held work waits for that.
struct Held {
    _open: Sender<()>,
    gate: Receiver<()>,
}

impl Global for Held {}

/// Runs `work` off the UI thread, as `background_spawn` does.
pub fn spawn<T: Send + 'static>(
    cx: &App,
    work: impl Future<Output = T> + Send + 'static,
) -> Task<T> {
    let gate = cx.try_global::<Held>().map(|held| held.gate.clone());
    cx.background_spawn(async move {
        if let Some(gate) = gate {
            gate.recv().await.ok();
        }
        work.await
    })
}

/// For a test host: work spawned from now on does not start while the app lives.
pub fn hold(cx: &mut App) {
    let (open, gate) = async_channel::bounded(1);
    cx.set_global(Held { _open: open, gate });
}
