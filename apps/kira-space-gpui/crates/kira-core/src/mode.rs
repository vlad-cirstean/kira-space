//! The module a window is in, so that it reopens there. A change is written after a quiet
//! moment; the window's flush barrier writes it at once and ends after the call.

use std::time::Duration;

use gpui::{Context, EventEmitter};
use kira_query::client;
use kira_wire::bridge;
use kira_wire::windowsvc::SetModeArgs;

use crate::log;
use crate::timer::Debounce;
use crate::windows::{Done, FlushBarriers, FlushHandle};

/// How long a mode change waits for another before it is written.
pub const PERSIST_DELAY: Duration = Duration::from_millis(150);

/// One id per module.
pub const MODES: [&str; 6] = ["ade", "automations", "git", "studio", "api", "docker"];

pub fn is_mode(key: &str) -> bool {
    MODES.contains(&key)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeChanged;

pub struct ModeStore {
    window_key: String,
    active: String,
    /// What the backend last got, or the mode it started with.
    written: String,
    write: Debounce<Self>,
    _barrier: FlushHandle,
}

impl EventEmitter<ModeChanged> for ModeStore {}

impl ModeStore {
    /// A window starts in `git` until the backend says otherwise (`hydrate`).
    pub fn new(window_key: &str, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let barrier = FlushBarriers::add(
            window_key,
            move |cx| {
                let flush = weak.update(cx, |store, cx| store.flush(cx));
                Box::pin(async move {
                    if let Ok(done) = flush {
                        done.await;
                    }
                })
            },
            cx,
        );
        Self {
            window_key: window_key.to_owned(),
            active: "git".to_owned(),
            written: "git".to_owned(),
            write: Debounce::new(PERSIST_DELAY),
            _barrier: barrier,
        }
    }

    pub fn active(&self) -> &str {
        &self.active
    }

    /// Sets the mode the backend stored, at boot, without writing it back.
    pub fn hydrate(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.active = mode.to_owned();
        self.written = mode.to_owned();
        cx.emit(ModeChanged);
        cx.notify();
    }

    pub fn set_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.active = mode.to_owned();
        self.write.call(cx, |store, cx| {
            store.send(cx);
        });
        cx.emit(ModeChanged);
        cx.notify();
    }

    /// Writes a pending change now; ends after the backend answered.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> Done {
        self.write.cancel();
        self.send(cx)
    }

    fn send(&mut self, cx: &mut Context<Self>) -> Done {
        let done = Done::new();
        if self.written == self.active {
            done.finish();
            return done;
        }
        let mode = self.active.clone();
        // Set at send, so a change back while the call runs is written too.
        let before = std::mem::replace(&mut self.written, mode.clone());
        let call = client::call(
            bridge::WINDOWS_SERVICE_SET_MODE,
            (SetModeArgs {
                window_key: self.window_key.clone(),
                mode: mode.clone(),
            },),
            cx,
        );
        let finished = done.clone();
        cx.spawn(async move |store, cx| {
            let answer = call.await;
            if let Err(error) = answer {
                store
                    .update(cx, |store, _| {
                        if store.written == mode {
                            store.written = before;
                        }
                    })
                    .ok();
                log::warn("mode", "cannot save the mode", Some(&error));
            }
            finished.finish();
        })
        .detach();
        done
    }
}
