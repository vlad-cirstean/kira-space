//! A log that grows by a click, for the follow-tail spec: the gallery pages are static.

use gpui::{Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px};
use kira_ui::log::{LogLine, log_lines};
use kira_ui::tokens::colours;
use kira_ui::{button, text};

/// Lines at the start; each click on `log-live-append` adds one.
const FIRST: u64 = 60;

pub(crate) struct LogLive {
    lines: u64,
}

impl LogLive {
    pub(crate) fn new() -> Self {
        Self { lines: FIRST }
    }
}

impl Render for LogLive {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = (0..self.lines)
            .map(|i| LogLine::new(i, "stdout", format!("line {i}")))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(12.0))
            .bg(colours::BG.hsla())
            .text_color(colours::FG.hsla())
            .child(
                button("log-live-append", "Append").on_click(cx.listener(|this, _, _, cx| {
                    this.lines += 1;
                    cx.notify();
                })),
            )
            .child(div().w(px(520.0)).h(px(140.0)).child(log_lines(
                "log-live",
                lines,
                "No output yet.",
            )))
            .child(text(format!("{} lines", self.lines)))
    }
}
