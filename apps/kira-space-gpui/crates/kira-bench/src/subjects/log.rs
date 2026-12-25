//! The virtualized log list every log view draws (Docker logs, script and run logs).

use gpui::{AppContext as _, IntoElement as _, ParentElement as _, Styled as _, div, px};
use kira_ui::log::{LogLine, log_lines};
use kira_ui::tokens::lengths;

use crate::env::{self, Args};
use crate::sample;

struct Page(std::rc::Rc<Vec<LogLine>>);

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

pub(super) fn run(args: Args) {
    let rows = args.rows.unwrap_or(100_000);
    env::run(async move |mut cx| {
        let cx = &mut cx;
        let lines = (0..rows)
            .map(|at| {
                let line = format!("\x1b[32mINFO\x1b[0m request {at} served in {}ms", at % 97);
                LogLine::new(at, "stdout", line)
            })
            .collect::<Vec<_>>();
        let lines = std::rc::Rc::new(lines);
        let window = env::open_window(cx, move |_, cx| cx.new(|_| Page(lines)).into()).await?;
        sample::frames(window, cx, 5).await?;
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
