//! A run's log: the first page read, then the pushed chunks.

use gpui::px;
use gpui_component::h_flex;
use gpui_component::v_flex;
use kira_ui::layout::grow;
use kira_ui::scale::LOG_MIN_H;

use crate::copy::copy_log_button;
use gpui::{
    App, Context, IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window,
};
use kira_core::behaviour::log_filter::plain_text;
use kira_core::behaviour::log_tail::{LogTail, TailChunk};
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_query::client;
use kira_query::error::error_text;
use kira_query::hub;
use kira_ui::controls::{ButtonSize, ButtonVariant};
use kira_ui::mark::mark;
use kira_wire::bridge as b;
use kira_wire::channels as w;
use kira_wire::scriptruns::{LogChunk, ReadLogArgs};

pub(crate) struct RunLog {
    tail: LogTail,
    _push: Subscription,
}

fn chunks(chunks: Vec<LogChunk>) -> Vec<TailChunk> {
    chunks
        .into_iter()
        .map(|chunk| TailChunk {
            seq: chunk.seq,
            stream: chunk.stream,
            text: chunk.text,
        })
        .collect()
}

impl RunLog {
    pub(crate) fn new(run_id: String, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let watched = run_id.clone();
        let push = hub::subscribe(w::SCRIPT_RUN_LOG_APPENDED, cx, move |push, cx| {
            let Ok(event) = push.payload else { return };
            if event.run_id != watched {
                return;
            }
            weak.update(cx, |this: &mut Self, cx| {
                if this.tail.pushed(chunks(event.chunks)) {
                    cx.notify();
                }
            })
            .ok();
        });
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_READ_LOG,
            (ReadLogArgs {
                id: run_id,
                after_seq: 0,
            },),
            cx,
        );
        LogTail::load(
            async move {
                let page = call.wait().await.map_err(|error| error_text(&error))?;
                Ok((chunks(page.chunks), page.truncated))
            },
            |this: &mut Self| &mut this.tail,
            cx,
        );
        Self {
            tail: LogTail::default(),
            _push: push,
        }
    }

    /// The whole log as copied text.
    fn text(&self, cx: &App) -> String {
        let lines = self.tail.lines();
        let mut out = Vec::with_capacity(lines.len() + 1);
        if self.tail.truncated() {
            out.push(t(cx, common::COPY_LOG_TRUNCATED_NOTICE, &[]));
        }
        out.extend(lines.iter().map(|l| plain_text(&l.text)));
        out.join("\n")
    }
}

impl Render for RunLog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let log = self.tail.view("run-log", cx);
        let weak = cx.weak_entity();
        let text = move |cx: &App| {
            weak.upgrade()
                .map(|this| this.read(cx).text(cx))
                .unwrap_or_default()
        };
        let none = self.tail.lines().is_empty();
        let copy = copy_log_button("run-log-copy", text, window, cx)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(none);
        mark(
            "script-run-log",
            v_flex()
                .flex_1()
                .min_h(px(LOG_MIN_H))
                .child(
                    h_flex()
                        .items_stretch()
                        .flex_none()
                        .justify_end()
                        .child(copy),
                )
                .child(grow().min_h_0().child(log)),
        )
    }
}

/// A log's follow switch, kept in the flag `flag` picks.
pub(crate) fn follow_into<V: 'static>(
    flag: fn(&mut V) -> &mut bool,
    cx: &Context<V>,
) -> impl Fn(bool, &mut Window, &mut App) + 'static {
    let weak = cx.weak_entity();
    move |follow, _, cx| {
        weak.update(cx, |this, cx| {
            *flag(this) = follow;
            cx.notify();
        })
        .ok();
    }
}
