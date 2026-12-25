//! A run's log: the first page read, then the pushed chunks.

use gpui::px;
use gpui_component::h_flex;
use gpui_component::v_flex;
use kira_ui::layout::spacer;
use kira_ui::scale::LOG_MIN_H;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window,
};
use kira_core::announce::announce;
use kira_core::behaviour::log_filter::plain_text;
use kira_core::behaviour::log_tail::{LogTail, TailChunk};
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_i18n::messages::catalog::common;
use kira_query::client;
use kira_query::error::error_text;
use kira_query::hub;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::mark;
use kira_wire::bridge as b;
use kira_wire::channels as w;
use kira_wire::scriptruns::{LogChunk, ReadLogArgs};

pub(crate) struct RunLog {
    tail: LogTail,
    /// The log was just copied; the button says so for a moment.
    copied: bool,
    clear_copied: Debounce<Self>,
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
            copied: false,
            clear_copied: Debounce::new(Duration::from_millis(1500)),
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let log = self.tail.view("run-log", cx);
        let weak = cx.weak_entity();
        let copy = action_button("run-log-copy")
            .icon("copy")
            .label(t(
                cx,
                if self.copied {
                    common::COPY_COPIED_LOG_ANNOUNCE
                } else {
                    common::ACTION_COPY_LOG_LABEL
                },
                &[],
            ))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(self.tail.lines().is_empty())
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| {
                    let text = this.text(cx);
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    announce(t(cx, common::COPY_COPIED_LOG_ANNOUNCE, &[]), cx);
                    this.copied = true;
                    this.clear_copied.call(cx, |this, cx| {
                        this.copied = false;
                        cx.notify();
                    });
                    cx.notify();
                })
                .ok();
            });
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
                .child(spacer().min_h_0().child(log)),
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
