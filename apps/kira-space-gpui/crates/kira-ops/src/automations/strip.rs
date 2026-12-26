//! Around a script's terminal: its run's status above, and once ended the result under it.

use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Window, div,
};
use gpui_component::v_flex;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_i18n::messages::catalog::automations;
use kira_ui::controls::{Tone, toned_icon};
use kira_ui::layout::row;
use kira_ui::mark::mark;
use kira_ui::overlay::{DelayedTooltip as _, tooltip_card, tooltip_of};
use kira_ui::scale::IconSize;
use kira_ui::scale::Space;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::timer::Interval;
use kira_ui::tokens::colours;

use super::data::Automations;
use super::flow::Win;
use super::outcome::RunResult;
use super::run_view::{elapsed_mark, status_mark};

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
        let mut out = v_flex().flex_none();
        let Some(run) = run else {
            return out;
        };
        if self.part == Part::Status {
            out = out.child(mark(
                "script-run-strip",
                row(Space::S3)
                    .pad_x(Space::S2)
                    .bg(colours::BG_ELEVATED.hsla())
                    .text_scale(TextSize::Sm)
                    .child(status_mark(&run, cx))
                    .child(elapsed_mark(
                        div().text_color(colours::FG_MUTED.hsla()),
                        &run,
                        cx,
                    )),
            ));
        }
        if self.part == Part::Outcome && run.state != "running" {
            self.result.update(cx, |result, cx| result.show(&run, cx));
            out = out.child(mark(
                "script-run-outcome",
                div()
                    .pad_x(Space::S2)
                    .pad_y(Space::S2)
                    .child(self.result.clone()),
            ));
        }
        out
    }
}

/// The mark of a smart script, the web's `SmartBadge`.
pub(crate) fn smart_badge(cx: &App) -> impl IntoElement {
    let hint = t(cx, automations::SMART_BADGE_TOOLTIP, &[]);
    mark(
        "script-ai-badge",
        toned_icon(Tone::Info, "sparkle", IconSize::Sm)
            .flex_none()
            .id("script-ai-badge")
            .delayed_tooltip(tooltip_of(tooltip_card(hint))),
    )
}
