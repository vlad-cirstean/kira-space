//! The virtualized log list every log view draws (Docker logs, script and run logs).

use gpui::{AppContext as _, IntoElement as _, ParentElement as _, Styled as _, div, px};
use kira_ui::log::{LogLine, log_lines};
use kira_ui::tokens::lengths;

use crate::env::{self, Args};
use crate::sample;

pub(super) struct Page(pub(super) std::rc::Rc<Vec<LogLine>>);

impl gpui::Render for Page {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let log = log_lines(
            "bench-log",
            self.0.clone(),
            "No output yet.",
            "Jump to latest",
        );
        div().size_full().child(log).into_any_element()
    }
}

pub(super) fn lines(rows: u64) -> std::rc::Rc<Vec<LogLine>> {
    let line = |at| {
        let line = format!("\x1b[32mINFO\x1b[0m request {at} served in {}ms", at % 97);
        LogLine::new(at, "stdout", line)
    };
    std::rc::Rc::new((0..rows).map(line).collect())
}

pub(super) fn run(args: Args) {
    let rows = args.rows.unwrap_or(100_000);
    env::run(async move |mut cx| {
        let cx = &mut cx;
        let lines = lines(rows);
        let window = env::open_window(cx, move |_, cx| cx.new(|_| Page(lines)).into()).await?;
        sample::frames(window, cx, 5).await?;
        if args.idle {
            return sample::idle("log", window, cx).await;
        }
        let content = rows as f32 * f32::from(px(lengths::ROW_HEIGHT - lengths::S_3));
        let case = format!("{rows} lines, ");
        sample::scroll_motions("log", &case, window, cx, content).await?;
        sample::emit(
            "log",
            &format!("{rows} lines"),
            "rss_mib",
            sample::rss_mib(),
        );
        Ok(())
    });
}
