//! Which phone controls which agent terminal. Desktop only.

use gpui::{App, Context};
use kira_query::{client, hub};
use kira_wire::bridge::{
    MOBILE_ACCESS_SERVICE_RECLAIM_TERMINAL, MOBILE_ACCESS_SERVICE_TERMINAL_HOLDS, MobileReclaimArgs,
};
use kira_wire::channels::MOBILE_TERMINALS;
use kira_wire::mobileterm::Hold;

use crate::log;

#[derive(Default)]
pub struct MobileTerminals {
    pub holds: Vec<Hold>,
    /// A push since the snapshot was asked for; the snapshot is older then.
    pushed: bool,
    subscription: Option<gpui::Subscription>,
}

impl MobileTerminals {
    pub fn hold_of(&self, terminal_id: &str) -> Option<&Hold> {
        self.holds.iter().find(|h| h.terminal_id == terminal_id)
    }

    pub fn count_for(&self, device_id: &str) -> usize {
        self.holds
            .iter()
            .filter(|h| h.device_id == device_id)
            .count()
    }

    pub fn follow(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        self.pushed = false;
        self.subscription = Some(hub::subscribe(MOBILE_TERMINALS, cx, {
            let weak = weak.clone();
            move |push, cx| {
                if let Ok(holds) = push.payload {
                    weak.update(cx, |this, cx| {
                        this.pushed = true;
                        this.holds = holds;
                        cx.notify();
                    })
                    .ok();
                }
            }
        }));
        let call = client::call(MOBILE_ACCESS_SERVICE_TERMINAL_HOLDS, [], cx);
        cx.spawn(async move |this, cx| {
            match call.wait().await {
                Ok(holds) => {
                    this.update(cx, |this, cx| {
                        if !this.pushed {
                            this.holds = holds;
                            cx.notify();
                        }
                    })
                    .ok();
                }
                Err(error) => log::warn("mobileTerminals", "cannot load holds", Some(&error)),
            };
        })
        .detach();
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
