//! The toolbar's run mark and elapsed time, from the tab's operations.

use std::time::Duration;

use gpui::prelude::*;
use gpui::{Context, SharedString, Subscription, div, px};
use gpui_component::ActiveTheme as _;
use kira_core::clock::Clock;
use kira_core::oplog::OpLog;
use kira_core::stores::Shared;
use kira_i18n::Translator;
use kira_i18n::format::duration;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{SpinnerIcon, spinner};
use kira_ui::timer::Interval;
use kira_ui::tokens::{colours, lengths};
use kira_ui::{mark, text};

use crate::view::say;

/// How often a running op's elapsed time is redrawn.
const TICK: Duration = Duration::from_millis(200);

/// Redraws the view as its tab's operations change, for `run_state`.
pub(crate) fn observe_ops<V: 'static>(cx: &mut Context<V>) -> Option<Subscription> {
    Shared::<OpLog>::try_get(cx).map(|log| cx.observe(&log, |_, _, cx| cx.notify()))
}

/// The toolbar's right-most item, so its text changing never moves a control. A running op wins
/// over a finished one, and an idle tab keeps the last duration. `tick` redraws the running time.
pub(crate) fn run_state<V: 'static>(
    tab_id: &str,
    tr: &Translator,
    tick: &mut Option<Interval>,
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let log = Shared::<OpLog>::try_get(cx);
    let op = log.as_ref().and_then(|log| {
        let records = &log.read(cx).records;
        let mine = |id: &Option<String>| id.as_deref() == Some(tab_id);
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
        Some(ms) => duration(tr, ms as f64).into(),
        None => "\u{2014}".into(),
    };
    if !running {
        *tick = None;
    } else if tick.is_none() {
        *tick = Some(Interval::new(TICK, cx, |_, cx| cx.notify()));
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
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(px(lengths::T_SM))
        .line_height(px(16.5))
        .text_color(colour)
        .child(mark("run-state-label", text(label)).font_data())
        .children(running.then(|| spinner(12.0, SpinnerIcon::Loading, None)));
    mark("run-state", state)
}
