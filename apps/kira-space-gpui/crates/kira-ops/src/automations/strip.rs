//! Around a script's terminal: its run's status above, and once ended the result under it.

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::clock::Clock;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_ui::controls::badge;
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::timer::Interval;
use kira_ui::tokens::{colours, lengths};

use super::data::Automations;
use super::flow::Win;
use super::outcome::RunResult;
use super::{state_label, state_variant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Status,
    Outcome,
}

pub(crate) struct ScriptStrip {
    part: Part,
    terminal_id: String,
    store: Entity<Automations>,
    result: Entity<RunResult>,
    tick: Option<Interval>,
    _watch: Subscription,
}

impl ScriptStrip {
    pub(crate) fn new(
        part: Part,
        terminal_id: &str,
        win: &SliceWindow,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = Automations::of(cx);
        let terminal = terminal_id.to_owned();
        let result = cx.new(|_| RunResult::new(Win::of(win), store.clone()).tailing(terminal));
        let watch = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            part,
            terminal_id: terminal_id.to_owned(),
            store,
            result,
            tick: None,
            _watch: watch,
        }
    }
}

impl Render for ScriptStrip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let run = self
            .store
            .read(cx)
            .runs()
            .iter()
            .find(|r| r.terminal_id == self.terminal_id)
            .cloned();
        let running =
            self.part == Part::Status && run.as_ref().is_some_and(|r| r.state == "running");
        if running != self.tick.is_some() {
            self.tick = running
                .then(|| Interval::new(std::time::Duration::from_secs(1), cx, |_, cx| cx.notify()));
        }
        let mut out = div().flex().flex_none().flex_col();
        let Some(run) = run else {
            return out;
        };
        if self.part == Part::Status {
            out = out.child(mark(
                "script-run-strip",
                div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_3))
                    .px(px(lengths::S_2))
                    .bg(colours::BG_ELEVATED.hsla())
                    .text_scale(TextSize::Sm)
                    .child(mark(
                        "run-status",
                        badge("run-status-badge")
                            .variant(state_variant(&run.state))
                            .label(t(cx, state_label(&run.state), &[])),
                    ))
                    .child(mark(
                        "run-elapsed",
                        div().text_color(colours::FG_MUTED.hsla()).child(text(
                            kira_core::runs::elapsed_text(&run, Clock::now(cx).as_millisecond()),
                        )),
                    )),
            ));
        }
        if self.part == Part::Outcome && run.state != "running" {
            self.result.update(cx, |result, cx| result.show(&run, cx));
            out = out.child(mark(
                "script-run-outcome",
                div()
                    .px(px(lengths::S_2))
                    .py(px(lengths::S_2))
                    .child(self.result.clone()),
            ));
        }
        out
    }
}
