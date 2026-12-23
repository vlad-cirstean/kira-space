//! The manual keep-awake toggle. One machine, so every window follows the same push.

use gpui::{App, Context, Subscription};
use kira_query::client;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{
    KEEP_AWAKE_SERVICE_SET_MANUAL, KEEP_AWAKE_SERVICE_STATUS, KeepAwakeSetManualArgs,
    KeepAwakeStatus,
};
use kira_wire::channels::KEEP_AWAKE_CHANGED;

use crate::log;

#[derive(Default)]
pub struct KeepAwake {
    status: Option<Hydrated<KeepAwakeStatus>>,
    /// Makes the store notify its observers when the state changes.
    watch: Option<Subscription>,
}

impl KeepAwake {
    /// A window opened after another toggled must not render stale.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        let status = hydrate(KEEP_AWAKE_CHANGED, KEEP_AWAKE_SERVICE_STATUS, [], cx);
        self.watch = Some(status.on_change(cx, |_, cx| cx.notify()));
        self.status = Some(status);
    }

    pub fn status(&self, cx: &App) -> KeepAwakeStatus {
        self.status
            .as_ref()
            .and_then(|s| s.state(cx).value.clone())
            .unwrap_or_default()
    }

    /// Turns the manual hold on or off; the answer is the new state.
    pub fn set_manual(&self, enabled: bool, cx: &mut Context<Self>) {
        let args = (KeepAwakeSetManualArgs { enabled },);
        let call = client::call(KEEP_AWAKE_SERVICE_SET_MANUAL, args, cx);
        cx.spawn(async move |this, cx| match call.await {
            Ok(status) => {
                this.update(cx, |this, cx| {
                    if let Some(held) = &this.status {
                        held.set(status, cx);
                    }
                })
                .ok();
            }
            Err(error) => log::warn("keep awake", "cannot set keep awake", Some(&error)),
        })
        .detach();
    }
}
