//! A log that grows by a click, for the follow-tail spec: the gallery pages are static.

use gpui::{Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px};
use kira_ui::controls::action_button;
use kira_ui::log::{LogLine, log_lines};
use kira_ui::text;
use kira_ui::tokens::colours;

use super::press;

/// Lines at the start; each click on `log-live-append` adds one.
const FIRST: u64 = 60;
/// Lines `log-batch-load` puts in the second log at once. Its last is wider than the log.
const BATCH: u64 = 200;

pub(crate) struct LogLive {
    lines: u64,
    batch: u64,
}

impl LogLive {
    pub(crate) fn new() -> Self {
        Self {
            lines: FIRST,
            batch: 0,
        }
    }
}

impl Render for LogLive {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines: Vec<LogLine> = (0..self.lines)
            .map(|i| LogLine::new(i, "stdout", format!("line {i}")))
            .collect();
        let batch: Vec<LogLine> = (0..self.batch)
            .map(|i| {
                let body = if i + 1 == BATCH {
                    format!("batch {i} {}", "wide ".repeat(60))
                } else {
                    format!("batch {i}")
                };
                LogLine::new(i, "stdout", body)
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(12.0))
            .bg(colours::BG.hsla())
            .text_color(colours::FG.hsla())
            .child(
                action_button("log-live-append")
                    .label("Append")
                    .on_press(press(cx, |this, _, cx| {
                        this.lines += 1;
                        cx.notify();
                    })),
            )
            .child(div().w(px(520.0)).h(px(140.0)).child(log_lines(
                "log-live",
                lines,
                "No output yet.",
                "Jump to latest",
            )))
            .child(text(format!("{} lines", self.lines)))
            .child(
                action_button("log-batch-load")
                    .label("Load")
                    .on_press(press(cx, |this, _, cx| {
                        this.batch = BATCH;
                        cx.notify();
                    })),
            )
            .child(div().w(px(520.0)).h(px(140.0)).child(log_lines(
                "log-batch",
                batch,
                "Nothing loaded.",
                "Jump to latest",
            )))
    }
}
