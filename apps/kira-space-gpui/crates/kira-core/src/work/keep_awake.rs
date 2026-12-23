//! The manual keep-awake toggle. One machine, so every window follows the same push.

use gpui::{App, Context};
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{KEEP_AWAKE_SERVICE_STATUS, KeepAwakeStatus};
use kira_wire::channels::KEEP_AWAKE_CHANGED;

#[derive(Default)]
pub struct KeepAwake {
    status: Option<Hydrated<KeepAwakeStatus>>,
}

impl KeepAwake {
    /// A window opened after another toggled must not render stale.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        self.status = Some(hydrate(
            KEEP_AWAKE_CHANGED,
            KEEP_AWAKE_SERVICE_STATUS,
            [],
            cx,
        ));
    }

    pub fn status(&self, cx: &App) -> KeepAwakeStatus {
        self.status
            .as_ref()
            .and_then(|s| s.state(cx).value.clone())
            .unwrap_or_default()
    }
}
