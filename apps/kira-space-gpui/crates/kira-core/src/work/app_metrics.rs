//! The latest CPU and memory sample for the status bar. The backend pushes every few seconds;
//! there is no snapshot call, so nothing shows before the first tick.

use gpui::{Context, Subscription};
use kira_query::hub;
use kira_wire::channels::APP_METRICS;
use kira_wire::metrics::Sample;

#[derive(Default)]
pub struct AppMetrics {
    pub sample: Option<Sample>,
    subscription: Option<Subscription>,
}

impl AppMetrics {
    /// Follows the metrics channel once.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        if self.subscription.is_some() {
            return;
        }
        let weak = cx.entity().downgrade();
        self.subscription = Some(hub::subscribe(APP_METRICS, cx, move |push, cx| {
            if let Ok(sample) = push.payload {
                weak.update(cx, |this, cx| {
                    // An equal sample must not redraw an idle window.
                    if this.sample.as_ref() != Some(&sample) {
                        this.sample = Some(sample);
                        cx.notify();
                    }
                })
                .ok();
            }
        }));
    }
}
