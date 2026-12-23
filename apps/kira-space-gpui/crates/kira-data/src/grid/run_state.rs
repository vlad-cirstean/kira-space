//! The toolbar's run mark and elapsed time, from the tab's operations.

use std::time::Duration;

use gpui::prelude::*;
use gpui::{Context, SharedString, div};
use kira_core::clock::Clock;
use kira_core::oplog::OpLog;
use kira_core::stores::Shared;
use kira_i18n::format::duration;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{SpinnerIcon, spinner};
use kira_ui::timer::Interval;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};

use super::DataView;
use crate::view::say;

/// How often a running op's elapsed time is redrawn.
const TICK: Duration = Duration::from_millis(200);

impl DataView {
    /// The toolbar's right-most item, so its text changing never moves a control. A running op wins
    /// over a finished one, and an idle tab keeps the last duration.
    pub(super) fn run_state(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let log = Shared::<OpLog>::try_get(cx);
        let op = log.as_ref().and_then(|log| {
            let records = &log.read(cx).records;
            let mine = |id: &Option<String>| id.as_deref() == Some(self.tab_id.as_str());
            records
                .iter()
                .find(|r| mine(&r.tab_id) && r.status == "running")
                .or_else(|| records.iter().find(|r| mine(&r.tab_id)))
        });
        let running = op.is_some_and(|op| op.status == "running");
        let failed = op.is_some_and(|op| op.status == "error");
        let ms = op.and_then(|op| {
            if !running {
                return op.duration_ms;
            }
            let [now, started] = [Clock::now(cx), op.started_at.parse().ok()?];
            Some(now.as_millisecond() - started.as_millisecond())
        });
        let label: SharedString = match ms {
            _ if failed => say(common::STATE_FAILED_STATUS, cx),
            Some(ms) => duration(&self.tr, ms as f64).into(),
            None => "\u{2014}".into(),
        };
        if !running {
            self.tick = None;
        } else if self.tick.is_none() {
            self.tick = Some(Interval::new(TICK, cx, |_, cx| cx.notify()));
        }
        let colour = match (running, failed) {
            (true, _) => colours::INFO,
            (false, true) => colours::ERROR,
            (false, false) => colours::FG_SUBTLE,
        };
        let state = div()
            .ml_auto()
            .flex()
            .items_center()
            .gap_1()
            .text_color(colour)
            .child(mark("run-state-label", text(label)))
            .children(running.then(|| spinner(12.0, SpinnerIcon::Loading, None)));
        mark("run-state", state)
    }
}
