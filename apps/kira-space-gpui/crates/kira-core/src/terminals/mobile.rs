//! Which phone controls which agent terminal. Desktop only.

use gpui::{App, Context};
use kira_query::client;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{
    MOBILE_ACCESS_SERVICE_RECLAIM_TERMINAL, MOBILE_ACCESS_SERVICE_TERMINAL_HOLDS, MobileReclaimArgs,
};
use kira_wire::channels::MOBILE_TERMINALS;
use kira_wire::mobileterm::Hold;

use crate::log;

#[derive(Default)]
pub struct MobileTerminals {
    holds: Option<Hydrated<Vec<Hold>>>,
}

impl MobileTerminals {
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        self.holds = Some(hydrate(
            MOBILE_TERMINALS,
            MOBILE_ACCESS_SERVICE_TERMINAL_HOLDS,
            [],
            cx,
        ));
    }

    pub fn holds<'a>(&'a self, cx: &'a App) -> &'a [Hold] {
        self.holds
            .as_ref()
            .and_then(|h| h.state(cx).value.as_deref())
            .unwrap_or_default()
    }

    pub fn hold_of<'a>(&'a self, terminal_id: &str, cx: &'a App) -> Option<&'a Hold> {
        self.holds(cx).iter().find(|h| h.terminal_id == terminal_id)
    }

    pub fn count_for(&self, device_id: &str, cx: &App) -> usize {
        self.holds(cx)
            .iter()
            .filter(|h| h.device_id == device_id)
            .count()
    }
}

/// Takes the terminal back from the phone. `size` is this window's fitted size; `None` keeps the
/// last reported one.
pub fn reclaim(terminal_id: &str, size: Option<(i64, i64)>, cx: &App) {
    let (cols, rows) = size.unwrap_or((0, 0));
    let call = client::call(
        MOBILE_ACCESS_SERVICE_RECLAIM_TERMINAL,
        (MobileReclaimArgs {
            terminal_id: terminal_id.to_owned(),
            cols,
            rows,
        },),
        cx,
    );
    cx.spawn(async move |_| {
        if let Err(error) = call.wait().await {
            log::warn("mobileTerminals", "reclaim failed", Some(&error));
        }
    })
    .detach();
}
